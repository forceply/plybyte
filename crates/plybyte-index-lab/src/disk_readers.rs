//! Native read adapters shared by P3 and the integration lab.
use crate::disk::{DiskRead, RecordVisitor};
use heed::{types::Bytes, Database as HDb, RoTxn};
use plybyte_core::{Error, Result};
#[cfg(feature = "persistent")]
use redb::{ReadOnlyTable, TableDefinition};
use std::ops::Bound;
#[cfg(feature = "persistent")]
pub const TABLE: TableDefinition<&[u8], &[u8]> = TableDefinition::new("p3");
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
#[cfg(feature = "persistent")]
pub struct Red(pub ReadOnlyTable<&'static [u8], &'static [u8]>);
#[cfg(feature = "persistent")]
impl DiskRead for Red {
    fn get(&self, k: &[u8], max_bytes: usize) -> Result<Option<Vec<u8>>> {
        self.0
            .get(k)
            .map_err(io)?
            .map(|v| {
                let b = v.value();
                if b.len() > max_bytes {
                    return Err(Error::Corrupt("record size limit".into()));
                }
                Ok(b.to_vec())
            })
            .transpose()
    }
    fn scan(&self, a: &[u8], b: &[u8], visit: &mut RecordVisitor<'_>) -> Result<()> {
        for r in self.0.range(a..b).map_err(io)? {
            let (k, v) = r.map_err(io)?;
            if !visit(k.value(), v.value())? {
                break;
            }
        }
        Ok(())
    }
    fn scan_all(&self, visit: &mut RecordVisitor<'_>) -> Result<()> {
        use redb::ReadableTable;
        for r in self.0.iter().map_err(io)? {
            let (k, v) = r.map_err(io)?;
            if !visit(k.value(), v.value())? {
                break;
            }
        }
        Ok(())
    }
}
pub struct Lmdb<'a> {
    pub table: HDb<Bytes, Bytes>,
    pub tx: &'a RoTxn<'a>,
}
impl DiskRead for Lmdb<'_> {
    fn get(&self, k: &[u8], max_bytes: usize) -> Result<Option<Vec<u8>>> {
        self.table
            .get(self.tx, k)
            .map_err(io)?
            .map(|b| {
                if b.len() > max_bytes {
                    return Err(Error::Corrupt("record size limit".into()));
                }
                Ok(b.to_vec())
            })
            .transpose()
    }
    fn scan(&self, a: &[u8], b: &[u8], visit: &mut RecordVisitor<'_>) -> Result<()> {
        let range = (Bound::Included(a), Bound::Excluded(b));
        for r in self.table.range(self.tx, &range).map_err(io)? {
            let (k, v) = r.map_err(io)?;
            if !visit(k, v)? {
                break;
            }
        }
        Ok(())
    }
    fn scan_all(&self, visit: &mut RecordVisitor<'_>) -> Result<()> {
        for r in self.table.iter(self.tx).map_err(io)? {
            let (k, v) = r.map_err(io)?;
            if !visit(k, v)? {
                break;
            }
        }
        Ok(())
    }
}
