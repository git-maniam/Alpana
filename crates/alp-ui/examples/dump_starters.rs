//! Writes each registered type's first starter to `<dir>/<id>.mmd` (QA helper).
fn main() {
    let dir = std::env::args().nth(1).expect("dir");
    for k in alp_diagrams::registry().all() {
        let text = alp_ui::gallery::starter_text(*k, 0);
        std::fs::write(format!("{dir}/{}.mmd", k.id().0), text).unwrap();
    }
}
