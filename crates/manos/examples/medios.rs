//! Qué suena, y qué pestaña de navegador lo muestra: `cargo run --example medios`.
//! Con `-- cerrar <parte del título>` cierra esa pestaña (la de delante de su ventana), aunque esté en pausa.
use manos::dominio::Tecla;
use manos::sistema;

fn main() -> anyhow::Result<()> {
    let ventanas = sistema::ventanas();
    let cerrar: Option<String> = std::env::args().nth(2).filter(|_| std::env::args().nth(1).as_deref() == Some("cerrar"));
    for m in manos::medios::listar()? {
        let pestana = sistema::pestana_que_suena(&m.titulo, &ventanas);
        println!(
            "{} · «{}» · {} · pestaña: {:?}",
            m.app,
            m.titulo,
            if m.sonando { "suena" } else { "en pausa" },
            pestana.as_ref().map(|v| &v.titulo)
        );
        if let (Some(t), Some(v)) = (&cerrar, &pestana) {
            if m.titulo.to_lowercase().contains(&t.to_lowercase()) {
                sistema::enfocar(v.id)?;
                if sistema::ventana_de_delante().is_some_and(|c| c.ventana.id == v.id) {
                    sistema::pulsar(&[Tecla::Ctrl, Tecla::Caracter('w')], 1)?;
                    println!("  cerrada");
                }
            }
        }
    }
    Ok(())
}
