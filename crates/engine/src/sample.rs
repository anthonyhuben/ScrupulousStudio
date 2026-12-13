//! User-supplied demonstration screenplay. The source file is bundled unchanged.
pub const TITLE: &str = "TURNING OVER A NEW LEAF";
pub const FDX: &str = include_str!("../../../assets/samples/turning-over-a-new-leaf.fdx");
pub const FOUNTAIN: &str = include_str!("../../../assets/samples/turning-over-a-new-leaf.fountain");
pub const SCRUPLE: &str = include_str!("../../../assets/samples/turning-over-a-new-leaf.scrupule");

pub fn document() -> crate::Result<scrupulous_studio_doc::Document> {
    Ok(scrupulous_switcher::fdx::read(FDX)?)
}
