//! La nube de partículas del orbe: puntos casi uniformes sobre una esfera de radio 1.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Punto {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Reparte `n` puntos sobre la esfera unitaria con la espiral de Fibonacci.
pub fn esfera(n: usize) -> Vec<Punto> {
    let aureo = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    (0..n)
        .map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let t = aureo * i as f32;
            Punto { x: r * t.cos(), y, z: r * t.sin() }
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn puntos_sobre_la_esfera() {
        let p = esfera(200);
        assert_eq!(p.len(), 200);
        assert!(p.iter().all(|q| ((q.x * q.x + q.y * q.y + q.z * q.z).sqrt() - 1.0).abs() < 1e-4));
    }
}
