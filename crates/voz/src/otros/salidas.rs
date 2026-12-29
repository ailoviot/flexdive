use crate::salidas::Salida;

pub fn lista() -> Vec<Salida> {
    super::sonido::salidas().into_iter().map(|(nombre, predeterminada)| Salida { nombre, predeterminada }).collect()
}
