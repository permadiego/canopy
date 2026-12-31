# Canopy

Analizador de uso de disco nativo para **Windows 10/11 (x64)** con lectura directa de la tabla **MFT de NTFS**, cálculo de *treemap squarified* en Rust y renderizado en **Canvas 2D** con interfaz **Glass UI** accesible (modo oscuro y claro).

---

## Aspectos técnicos destacados

- **Escaneo rápido por NTFS MFT (`crates/scan-core`):** lee directamente la Master File Table en volúmenes NTFS cuando se ejecuta como administrador, con *fallback* automático a recorrido paralelo del sistema de archivos (`rayon`) en carpetas o volúmenes no NTFS.
  - Referencia medida en unidad `C:` real: **~1,32 millones de archivos / 222.000 carpetas (350 GB) en ~2,0 s**.
- **Motor de treemap anidado (`crates/treemap`):** layout *squarified* jerárquico codificado en un buffer binario compacto (`ArrayBuffer`) para minimizar overhead IPC entre Rust y el WebView.
- **Renderizado Canvas 2D de baja latencia (`ui/`):** búfer de píxeles 2D con precalentamiento de glifos (`warmText()`), logrando **~16 ms** en primer pintado y **~4 ms** en redibujos posteriores.
- **Filtros combinados y UX de teclado:** sintaxis de filtro (`*.mp4`, `>500MB <2GB`, `<6m`, texto), filtrado en un clic por extensión desde el panel lateral, atajos de teclado (`Ctrl+F`, `P`, `Alt+↑`, `1–4`, `+/-`, `Enter`, `Supr`, `F5`), navegación por teclado en menús y soporte ARIA / `prefers-reduced-motion`.

---

## Arquitectura

```text
crates/scan-core   Escáner NTFS MFT + recorrido paralelo -> árbol compacto en memoria
crates/treemap     Motor de layout squarified anidado -> rectángulos en preorden
src-tauri          Backend Tauri 2 (comandos IPC, filtros, categorías, papelera, export CSV/JSON)
ui                 Interfaz Svelte 5 + TypeScript + Canvas 2D (Glass UI oscuro/claro)
```

---

## Requisitos para compilar

- **Windows 10/11 x64** (usa APIs Win32 y WebView2)
- **Rust** (toolchain MSVC estable, `rustc >= 1.80`)
- **Node.js** (`>= 20`) y `npm`

---

## Compilación desde cero

### 1. Compilar el frontend (`ui/dist`)
```powershell
cd ui
npm ci
npm run build
```

### 2. Compilar el binario nativo en modo release
```powershell
cd ..
cargo build --release -p canopy
```
El ejecutable queda en `target\release\canopy.exe` (con la interfaz embebida vía la feature `custom-protocol`).

### Modo desarrollo (Vite + Tauri)
```powershell
# Terminal 1
cd ui
npm run dev

# Terminal 2
cargo run -p canopy --no-default-features
```

> **Nota sobre permisos:** para leer directamente la MFT de NTFS (`\\.\C:`), Windows requiere ejecutar `canopy.exe` como administrador. Sin elevación funciona normalmente mediante recorrido paralelo de carpetas y ofrece un botón para relanzar con permisos elevados.

---

## Atajos de teclado

| Atajo | Acción |
| --- | --- |
| `Ctrl+F` | Enfocar cuadro de filtro |
| `P` | Mostrar / ocultar panel lateral |
| `Retroceso` / `Alt+↑` | Subir un nivel de carpeta |
| `1` – `4` | Cambiar modo de color (Carpeta, Tipo, Antigüedad, Tamaño) |
| `+` / `-` o rueda | Ajustar profundidad visible del mapa |
| `Enter` | Entrar en la carpeta seleccionada |
| `Ctrl+C` | Copiar ruta del elemento seleccionado |
| `Supr` | Enviar elemento seleccionado a la Papelera (con confirmación) |
| `F5` | Re-escanear la unidad o carpeta actual |
