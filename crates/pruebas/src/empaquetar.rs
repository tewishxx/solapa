//! Empaqueta páginas en todos los formatos admitidos.
use flate2::{Compression, write::ZlibEncoder};
use rars::{ArchiveVersion, Builder};
use sevenz_rust2::{ArchiveEntry, ArchiveWriter, SourceReader};
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub type Archivos = Vec<(String, Vec<u8>)>;

pub fn cbz(archivos: &[(String, Vec<u8>)], metodo: CompressionMethod) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    for (n, d) in archivos {
        z.start_file(n.as_str(), SimpleFileOptions::default().compression_method(metodo)).expect("zip");
        z.write_all(d).expect("zip");
    }
    z.finish().expect("zip").into_inner()
}

pub fn cbz_cifrado(archivos: &[(String, Vec<u8>)], clave: &str) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    for (n, d) in archivos {
        let o = SimpleFileOptions::default().with_aes_encryption(zip::AesMode::Aes256, clave);
        z.start_file(n.as_str(), o).expect("zip");
        z.write_all(d).expect("zip");
    }
    z.finish().expect("zip").into_inner()
}

pub fn cbr(
    archivos: &[(String, Vec<u8>)],
    version: ArchiveVersion,
    solido: bool,
    guardar: bool,
    clave: Option<&str>,
) -> Vec<u8> {
    let mut b = Builder::new(version).solid(solido).store(guardar).password(clave.map(|c| c.as_bytes().to_vec()));
    for (n, d) in archivos {
        b.add_bytes(n.as_bytes().to_vec(), d.clone(), None, None).expect("rar");
    }
    b.to_bytes().expect("rar")
}

pub fn cb7(archivos: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut w = ArchiveWriter::new(Cursor::new(Vec::new())).expect("7z");
    let entradas: Vec<_> = archivos.iter().map(|(n, _)| ArchiveEntry::new_file(n)).collect();
    let lectores: Vec<SourceReader<Cursor<Vec<u8>>>> =
        archivos.iter().map(|(_, d)| SourceReader::new(Cursor::new(d.clone()))).collect();
    w.push_archive_entries(entradas, lectores).expect("7z");
    w.finish().expect("7z").into_inner()
}

/// PDF con un JPEG por página. `moderno` usa tabla en flujo y objetos comprimidos; si no, la tabla clásica.
#[expect(clippy::needless_range_loop, reason = "k es un número de objeto, no solo un índice")]
pub fn pdf(jpegs: &[(Vec<u8>, u32, u32)], moderno: bool) -> Vec<u8> {
    let mut s = b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let n = jpegs.len();
    // 1 catálogo, 2 árbol, y por página: 3+3i página, 4+3i contenido, 5+3i imagen.
    let mut pos = vec![0usize; 3 + 3 * n];
    let mut sueltos: Vec<(usize, String)> = vec![
        (1, "<</Type/Catalog/Pages 2 0 R>>".into()),
        (2, {
            let kids: String = (0..n).map(|i| format!("{} 0 R ", 3 + 3 * i)).collect();
            format!("<</Type/Pages/Count {n}/MediaBox[0 0 600 900]/Kids[{kids}]>>")
        }),
    ];
    for (i, (_, w, h)) in jpegs.iter().enumerate() {
        let (p, c, x) = (3 + 3 * i, 4 + 3 * i, 5 + 3 * i);
        sueltos.push((p, format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 {w} {h}]/Contents {c} 0 R/Resources<</XObject<</I {x} 0 R>>>>/Annots[<</P 3 0 R/Dest[{} 0 R/Fit]>>]>>",
            3 + 3 * ((i + 1) % n)
        )));
    }
    for (i, (j, w, h)) in jpegs.iter().enumerate() {
        let (c, x) = (4 + 3 * i, 5 + 3 * i);
        let orden = format!("q {w} 0 0 {h} 0 0 cm /I Do Q");
        pos[c] = s.len();
        s.extend(format!("{c} 0 obj\n<</Length {}>>stream\n{orden}\nendstream\nendobj\n", orden.len()).bytes());
        pos[x] = s.len();
        s.extend(format!("{x} 0 obj\n<</Type/XObject/Subtype/Image/Width {w}/Height {h}/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/DCTDecode/Length {}>>stream\n", j.len()).bytes());
        s.extend_from_slice(j);
        s.extend_from_slice(b"\nendstream\nendobj\n");
    }
    let total = 3 + 3 * n;
    if !moderno {
        for (k, t) in &sueltos {
            pos[*k] = s.len();
            s.extend(format!("{k} 0 obj\n{t}\nendobj\n").bytes());
        }
        let x = s.len();
        s.extend(format!("xref\n0 {total}\n0000000000 65535 f \n").bytes());
        for p in &pos[1..] {
            s.extend(format!("{p:010} 00000 n \n").bytes());
        }
        s.extend(format!("trailer\n<</Size {total}/Root 1 0 R>>\nstartxref\n{x}\n%%EOF\n").bytes());
        return s;
    }
    let zlib = |d: &[u8]| {
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(d).expect("zlib");
        z.finish().expect("zlib")
    };
    let (mut cab, mut cuerpo) = (String::new(), String::new());
    for (k, t) in &sueltos {
        cab.push_str(&format!("{k} {} ", cuerpo.len()));
        cuerpo.push_str(t);
        cuerpo.push(' ');
    }
    let datos = zlib(format!("{cab}{cuerpo}").as_bytes());
    let (os, xr) = (total, total + 1);
    let pos_os = s.len();
    s.extend(
        format!(
            "{os} 0 obj\n<</Type/ObjStm/N {}/First {}/Filter/FlateDecode/Length {}>>stream\n",
            sueltos.len(),
            cab.len(),
            datos.len()
        )
        .bytes(),
    );
    s.extend_from_slice(&datos);
    s.extend_from_slice(b"\nendstream\nendobj\n");
    let pos_x = s.len();
    // Filas de 1+4+2 bytes con el predictor «arriba», como hacen los programas de verdad.
    let mut filas = Vec::new();
    let mut previa = [0u8; 7];
    for k in 0..total + 2 {
        let (t, a, b) = if k == 0 {
            (0u8, 0u32, 65535u16)
        } else if let Some(i) = sueltos.iter().position(|(n, _)| *n == k) {
            (2, os as u32, i as u16)
        } else if k == os {
            (1, pos_os as u32, 0)
        } else if k == xr {
            (1, pos_x as u32, 0)
        } else {
            (1, pos[k] as u32, 0)
        };
        let mut f = [0u8; 7];
        f[0] = t;
        f[1..5].copy_from_slice(&a.to_be_bytes());
        f[5..].copy_from_slice(&b.to_be_bytes());
        filas.push(2);
        filas.extend(f.iter().zip(previa).map(|(x, p)| x.wrapping_sub(p)));
        previa = f;
    }
    let datos = zlib(&filas);
    s.extend(format!("{xr} 0 obj\n<</Type/XRef/Size {}/W[1 4 2]/Root 1 0 R/Filter/FlateDecode/DecodeParms<</Predictor 12/Columns 7>>/Length {}>>stream\n", total + 2, datos.len()).bytes());
    s.extend_from_slice(&datos);
    s.extend(format!("\nendstream\nendobj\nstartxref\n{pos_x}\n%%EOF\n").bytes());
    s
}
