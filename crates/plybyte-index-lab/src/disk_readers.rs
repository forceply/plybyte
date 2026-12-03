//! Native read adapters shared by P3 and the integration lab.
use crate::disk::{DiskRead, RecordVisitor};
use heed::{types::Bytes, Database as HDb, RoTxn};
use plybyte_core::{Error, Result};
use redb::{ReadOnlyTable, TableDefinition};
use std::ops::Bound;
pub const TABLE: TableDefinition<&[u8], &[u8]> = TableDefinition::new("p3");
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
pub struct Red(pub ReadOnlyTable<&'static [u8], &'static [u8]>);
impl DiskRead for Red {
    fn get(&self, k: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.0.get(k).map_err(io)?.map(|v| v.value().to_vec()))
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
}
pub struct Lmdb<'a> {
    pub table: HDb<Bytes, Bytes>,
    pub tx: &'a RoTxn<'a>,
}
impl DiskRead for Lmdb<'_> {
    fn get(&self, k: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.table.get(self.tx, k).map_err(io)?.map(<[u8]>::to_vec))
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
}
