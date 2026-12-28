#!/usr/bin/env python3
"""Escribe LICENCIAS-TERCEROS.md con las dependencias que van dentro de la app y sus textos.
Uso: python3 herramientas/empaquetado/licencias.py   (necesita cargo; no usa la red si ya están descargadas)"""
import json, pathlib, re, subprocess

def cargo(*a):
    return subprocess.run(["cargo", *a, "--locked"], check=True, capture_output=True, text=True).stdout

usadas = set()
for t in ("aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc", "x86_64-pc-windows-gnullvm"):
    for l in cargo("tree", "-p", "solapa", "-e", "normal", "--prefix", "none", "--target", t, "-f", "{p}").splitlines():
        n, v = l.split()[:2]
        usadas.add((n, v.lstrip("v")))

textos, filas = {}, []
for p in json.loads(cargo("metadata", "--format-version", "1"))["packages"]:
    if (p["name"], p["version"]) not in usadas or p["name"].startswith("solapa"):
        continue
    web = p["repository"] or f"https://crates.io/crates/{p['name']}"
    filas.append((p["name"], p["version"], p["license"] or "ver texto", web))
    for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()):
        if f.is_file() and re.match(r"(?i)(licen[cs]e|copying|notice|unlicense)", f.name):
            t = f.read_text(errors="replace").strip()
            textos.setdefault(t, []).append(f"{p['name']} {p['version']}")

s = ["# Licencias de terceros", "",
     "Solapa incluye estas bibliotecas. El código de cada una está en su enlace y en crates.io.", "",
     "| Biblioteca | Versión | Licencia |", "| --- | --- | --- |"]
s += [f"| [{n}]({w}) | {v} | {l} |" for n, v, l, w in sorted(filas)]
s += ["", "## Textos", ""]
for t, q in sorted(textos.items(), key=lambda x: x[1]):
    s += [f"### {', '.join(sorted(set(q)))}", "", "````text", t, "````", ""]
pathlib.Path("LICENCIAS-TERCEROS.md").write_text("\n".join(s))
print(len(filas), "bibliotecas,", len(textos), "textos")
