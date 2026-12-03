//! Full-table integrity screening for immutable, trusted generation publication.
//! SHA256 per length-delimited record, XOR accumulator + record count (order independent).
//! Detects accidental mutation, insertion and deletion; not authentication against a writer
//! able to replace the manifest. No per-query integrity claim.
use super::*;
use sha2::{Digest, Sha256};
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Seal {
    records: u64,
    digest: [u8; 32],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SealReport {
    pub records: u64,
}
impl Seal {
    pub fn add(&mut self, k: &[u8], v: &[u8]) -> Result<()> {
        let mut h = Sha256::new();
        h.update((k.len() as u64).to_le_bytes());
        h.update(k);
        h.update((v.len() as u64).to_le_bytes());
        h.update(v);
        for (a, b) in self.digest.iter_mut().zip(h.finalize()) {
            *a ^= b;
        }
        self.records = self
            .records
            .checked_add(1)
            .ok_or_else(|| err("record count overflow"))?;
        Ok(())
    }
    pub fn append_manifest(&self, v: &mut Vec<u8>) {
        v.extend(self.records.to_le_bytes());
        v.extend(self.digest);
        let hash = Sha256::digest(&*v);
        v.extend(hash);
    }
    pub fn from_manifest(v: &[u8]) -> Result<Self> {
        if Sha256::digest(&v[..90]).as_slice() != &v[90..122] {
            return Err(err("manifest checksum"));
        }
        Ok(Self {
            records: u64_at(v, 50)?,
            digest: v[58..90].try_into().unwrap(),
        })
    }
}
impl<R: DiskRead> DiskIndex<'_, R> {
    /// Verify every sealed record in one pinned snapshot, before exposing results.
    pub fn verify_seal(&self, cancel: &Cancel) -> Result<SealReport> {
        cancel.check()?;
        let mut seal = Seal::default();
        self.read.scan_all(&mut |k, v| {
            cancel.check()?;
            if k == MANIFEST {
                return Ok(true);
            }
            let valid = match k.first() {
                Some(0) => {
                    k == sidecar::META && self.metadata.is_some() && v.len() <= 128 * 1024 * 1024
                }
                Some(1) => k.len() == 41 && v.len() <= MAX_BLOCK + 17,
                Some(2) => k.len() == 49 && v.len() <= MAX_BLOCK,
                Some(3) => k.len() == 17 && v.len() <= MAX_BLOCK,
                Some(4 | 5) => self.metadata.is_some() && k.len() == 41 && v.len() <= MAX_BLOCK,
                Some(6) => self.metadata.is_some() && k.len() == 9 && v.len() == 217,
                _ => false,
            };
            if !valid {
                return Err(err("unexpected sealed record shape"));
            }
            seal.add(k, v)?;
            Ok(true)
        })?;
        if seal != self.seal {
            return Err(err("sealed record count/digest mismatch"));
        }
        cancel.check()?;
        Ok(SealReport {
            records: seal.records,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Records(BTreeMap<Vec<u8>, Vec<u8>>);
    impl DiskRead for Records {
        fn get(&self, k: &[u8], max: usize) -> Result<Option<Vec<u8>>> {
            self.0
                .get(k)
                .map(|v| {
                    if v.len() > max {
                        Err(err("record limit"))
                    } else {
                        Ok(v.clone())
                    }
                })
                .transpose()
        }
        fn scan(&self, a: &[u8], b: &[u8], visit: &mut RecordVisitor<'_>) -> Result<()> {
            for (k, v) in self
                .0
                .range::<[u8], _>((std::ops::Bound::Included(a), std::ops::Bound::Excluded(b)))
            {
                if !visit(k, v)? {
                    break;
                }
            }
            Ok(())
        }
        fn scan_all(&self, visit: &mut RecordVisitor<'_>) -> Result<()> {
            for (k, v) in &self.0 {
                if !visit(k, v)? {
                    break;
                }
            }
            Ok(())
        }
    }
    #[test]
    fn seal_detects_mutation_removal_insertion_and_manifest_damage() {
        let c = Cancel::default();
        let id = SnapshotId {
            source: [8; 16],
            generation: 2,
        };
        let g = plybyte_conformance::sample_game();
        let mut records = Records(BTreeMap::new());
        build_disk_hybrid(
            id,
            [g],
            &std::env::temp_dir(),
            BuildLimits {
                max_scratch_bytes: 1024 * 1024,
                max_partition_records: 10000,
            },
            &c,
            |k, v| {
                assert!(records.0.insert(k.to_vec(), v.to_vec()).is_none());
                Ok(())
            },
        )
        .unwrap();
        let idx = DiskIndex::open(&records, id, &c).unwrap();
        assert!(idx.verify_seal(&c).unwrap().records > 0);
        let original = records.0.clone();
        let key = records.0.keys().find(|k| k[0] == 6).unwrap().clone();
        records.0.get_mut(&key).unwrap()[0] ^= 1;
        assert!(matches!(
            DiskIndex::open(&records, id, &c).unwrap().verify_seal(&c),
            Err(Error::Corrupt(_))
        ));
        records.0 = original.clone();
        records.0.remove(&key);
        assert!(matches!(
            DiskIndex::open(&records, id, &c).unwrap().verify_seal(&c),
            Err(Error::Corrupt(_))
        ));
        records.0 = original.clone();
        records.0.insert(vec![255], vec![1]);
        assert!(matches!(
            DiskIndex::open(&records, id, &c).unwrap().verify_seal(&c),
            Err(Error::Corrupt(_))
        ));
        records.0 = original.clone();
        records.0.get_mut(MANIFEST).unwrap()[33] ^= 1;
        assert!(matches!(
            DiskIndex::open(&records, id, &c),
            Err(Error::Corrupt(_))
        ));
        records.0 = original;
        let idx = DiskIndex::open(&records, id, &c).unwrap();
        c.cancel();
        assert_eq!(idx.verify_seal(&c), Err(Error::Cancelled));
    }
}
