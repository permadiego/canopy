// Árbol simulado y determinista con forma de disco C: real (~345 GB, ~150 k nodos).
// Los nodos se crean en preorden: el subárbol de i es el rango [i, end[i]).

const EXT_CAT: Record<string, number> = {};
const CAT_EXTS: [number, string][] = [
  [1, 'mp4 mkv avi mov wmv webm m4v ts flv'],
  [2, 'mp3 flac wav ogg m4a aac wma opus'],
  [3, 'jpg jpeg png gif bmp webp tif tiff psd raw heic dds tga svg ico'],
  [4, 'zip rar 7z gz tar xz bz2 zst cab cpk pak'],
  [5, 'iso img vhd vhdx vmdk wim esd bin'],
  [6, 'rs c cpp h hpp cs java py js ts go lua json toml yaml xml html css sh bat ps1'],
  [7, 'pdf doc docx xls xlsx ppt pptx txt md rtf odt epub csv'],
  [8, 'exe dll sys msi so drv ocx efi'],
  [9, 'db sqlite dat bak log mdf pdb ldb idx bundle assets'],
  [10, 'tmp temp cache crdownload part old'],
];
for (const [c, list] of CAT_EXTS) for (const e of list.split(' ')) EXT_CAT[e] = c;
const SYSTEM_NAMES = new Set(['pagefile.sys', 'hiberfil.sys', 'swapfile.sys']);

export function categoryOf(name: string, ext: string): number {
  const n = name.toLowerCase();
  if (SYSTEM_NAMES.has(n) || (n.startsWith('$') && !ext)) return 11;
  if (!ext) return 0;
  return EXT_CAT[ext] ?? 12;
}

function extOf(name: string): string {
  const i = name.lastIndexOf('.');
  return i > 0 ? name.slice(i + 1).toLowerCase() : '';
}

function mulberry32(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const KB = 1024;
const MB = 1024 * KB;
const GB = 1024 * MB;

export class MockTree {
  name: string[] = [];
  parent: number[] = [];
  isDir: boolean[] = [];
  logical: number[] = [];
  alloc: number[] = [];
  mtime: number[] = [];
  ext: string[] = [];
  cat: number[] = [];
  hardlink: boolean[] = [];
  unreadable: boolean[] = [];
  children: number[][] = [];
  end: number[] = [];
  removed: boolean[] = [];
  rootPath: string;
  now: number;

  constructor(rootPath: string, now: number) {
    this.rootPath = rootPath;
    this.now = now;
  }

  get count() {
    return this.name.length;
  }

  add(name: string, dir: boolean, parent: number, size: number, ageDays: number): number {
    const id = this.name.length;
    const ext = dir ? '' : extOf(name);
    this.name.push(name);
    this.parent.push(parent);
    this.isDir.push(dir);
    this.logical.push(dir ? 0 : size);
    // Archivos residentes en la MFT (< ~700 B) no ocupan clústeres
    this.alloc.push(dir ? 0 : size < 700 ? 0 : Math.ceil(size / 4096) * 4096);
    this.mtime.push(Math.round(this.now - ageDays * 86400));
    this.ext.push(ext);
    this.cat.push(dir ? 255 : categoryOf(name, ext));
    this.hardlink.push(false);
    this.unreadable.push(false);
    this.children.push([]);
    this.end.push(id + 1);
    this.removed.push(false);
    if (parent >= 0) this.children[parent].push(id);
    return id;
  }

  path(id: number): string {
    const parts: string[] = [];
    let i = id;
    while (i > 0) {
      parts.push(this.name[i]);
      i = this.parent[i];
    }
    parts.reverse();
    const base = this.rootPath.endsWith('\\') ? this.rootPath : this.rootPath + '\\';
    return parts.length ? base + parts.join('\\') : this.rootPath;
  }

  find(path: string): number {
    const norm = (s: string) => s.replace(/[\\/]+$/, '').toLowerCase();
    const target = norm(path.replace(/\//g, '\\'));
    if (target === norm(this.rootPath)) return 0;
    const base = norm(this.rootPath);
    if (!target.startsWith(base + '\\')) return -1;
    const segs = target.slice(base.length + 1).split(/[\\/]/);
    let cur = 0;
    for (const s of segs) {
      const next = this.children[cur].find((c) => this.name[c].toLowerCase() === s);
      if (next === undefined) return -1;
      cur = next;
    }
    return cur;
  }
}

/** Constructor en preorden con pila de carpetas. */
class Builder {
  t: MockTree;
  stack: number[] = [];
  r: () => number;
  constructor(t: MockTree, seed: number) {
    this.t = t;
    this.r = mulberry32(seed);
  }
  get cur() {
    return this.stack[this.stack.length - 1];
  }
  gauss() {
    let u = 0;
    let v = 0;
    while (u === 0) u = this.r();
    while (v === 0) v = this.r();
    return Math.sqrt(-2 * Math.log(u)) * Math.cos(2 * Math.PI * v);
  }
  logn(median: number, sigma: number) {
    return Math.max(0, Math.round(median * Math.exp(sigma * this.gauss())));
  }
  int(a: number, b: number) {
    return a + Math.floor(this.r() * (b - a + 1));
  }
  pick<T>(a: T[]): T {
    return a[Math.floor(this.r() * a.length)];
  }
  age(minD: number, maxD: number) {
    // sesgo hacia lo reciente
    const u = this.r() ** 2;
    return minD + u * (maxD - minD);
  }
  hex(n: number) {
    let s = '';
    for (let i = 0; i < n; i++) s += '0123456789abcdef'[Math.floor(this.r() * 16)];
    return s;
  }
  dir(name: string, fn?: () => void, ageDays = 200): number {
    const id = this.t.add(name, true, this.stack.length ? this.cur : -1, 0, ageDays);
    this.stack.push(id);
    fn?.();
    this.stack.pop();
    this.t.end[id] = this.t.count;
    return id;
  }
  file(name: string, size: number, ageDays: number): number {
    return this.t.add(name, false, this.cur, size, ageDays);
  }
  files(n: number, nameFn: (i: number) => string, median: number, sigma: number, minAge: number, maxAge: number) {
    for (let i = 0; i < n; i++) this.file(nameFn(i), this.logn(median, sigma), this.age(minAge, maxAge));
  }
}

const WORDS = ['core', 'net', 'ui', 'shell', 'media', 'audio', 'video', 'data', 'sync', 'cloud', 'graphics', 'input', 'print', 'search', 'update', 'crypt', 'web', 'store', 'mail', 'game', 'help', 'host', 'kernel', 'power', 'sensor', 'speech', 'storage', 'text', 'time', 'user'];

export function buildDriveC(now: number): MockTree {
  const t = new MockTree('C:\\', now);
  const b = new Builder(t, 1234567);
  const word = () => b.pick(WORDS);

  b.dir('', () => {
    b.dir('$Recycle.Bin', () => {
      b.dir('S-1-5-21-3623811015-3361044348-30300820-1001', () => {
        b.file('$RZK3P1Q.zip', 1.3 * GB, 12);
        b.file('$R0A9F2M.mp4', 840 * MB, 30);
        b.files(40, (i) => `$R${b.hex(6).toUpperCase()}${i}.tmp`, 200 * KB, 2, 1, 60);
      });
    }, 12);

    b.dir('Games', () => {
      b.dir('SteamLibrary', () => {
        b.dir('steamapps', () => {
          b.dir('common', () => {
            b.dir('Cyberpunk 2077', () => {
              b.dir('archive', () => b.dir('pc', () => b.dir('content', () => {
                for (let i = 0; i < 28; i++) b.file(`basegame_${i + 1}_${b.pick(['engine', 'gamedata', 'textures', 'audio', 'lang'])}.archive`, b.logn(700 * MB, 0.7), b.age(30, 400));
              })));
              b.dir('bin', () => b.dir('x64', () => b.files(260, (i) => `${word()}${i}.dll`, 1.2 * MB, 1.4, 30, 400)));
              b.dir('r6', () => {
                b.dir('scripts', () => b.files(1400, (i) => `${word()}_${i}.reds`, 6 * KB, 1.2, 30, 400));
                b.dir('cache', () => b.files(30, (i) => `cache_${i}.bin`, 40 * MB, 1, 1, 30));
              });
              b.dir('engine', () => b.files(500, (i) => `${word()}_${i}.ini`, 3 * KB, 1, 30, 400));
            }, 40);
            b.dir("Baldurs Gate 3", () => {
              b.dir('Data', () => {
                for (const n of ['Gustav', 'GustavDev', 'Textures', 'VirtualTextures', 'Models', 'Engine', 'SharedSounds', 'Shared', 'Effects', 'Game', 'Icons', 'LowTex', 'Materials', 'English', 'Video'])
                  b.file(`${n}.pak`, b.logn(0.9 * GB, 0.9), b.age(20, 300));
                b.dir('Localization', () => b.files(40, (i) => `lang_${i}.pak`, 60 * MB, 1, 20, 300));
              });
              b.dir('bin', () => b.files(180, (i) => `${word()}${i}.dll`, 2 * MB, 1.2, 20, 300));
            }, 20);
            b.dir('Hades II', () => {
              b.dir('Content', () => {
                for (const sub of ['Audio', 'Packages', 'Maps', 'Scripts', 'Subtitles', 'Movies'])
                  b.dir(sub, () => b.files(sub === 'Movies' ? 60 : 500, (i) => `${sub.toLowerCase()}_${i}.${sub === 'Movies' ? 'bik' : sub === 'Audio' ? 'fsb' : 'pkg'}`, sub === 'Movies' ? 40 * MB : 2 * MB, 1.3, 5, 120));
              });
              b.file('Hades2.exe', 85 * MB, 5);
            }, 5);
            b.dir('Stardew Valley', () => {
              b.dir('Content', () => b.files(2200, (i) => `${word()}_${i}.xnb`, 90 * KB, 1.5, 200, 900));
              b.file('Stardew Valley.dll', 12 * MB, 200);
            });
          });
          b.dir('shadercache', () => {
            for (let g = 0; g < 14; g++) b.dir(`${1000000 + g * 7919}`, () => b.files(60, (i) => `fozpipelinesv6_${i}.foz`, 1.6 * MB, 1.5, 1, 90));
          });
          b.dir('downloading', () => b.dir('2358720', () => b.file('state_2358720_2358721.patch', 2.8 * GB, 0.2)), 0.2);
        });
      });
    }, 20);

    b.dir('PerfLogs', () => {}, 900);

    b.dir('Program Files', () => {
      b.dir('Microsoft Office', () => b.dir('root', () => b.dir('Office16', () => {
        b.files(1500, (i) => `${word()}${i}.dll`, 1.3 * MB, 1.5, 20, 300);
        for (const n of ['WINWORD.EXE', 'EXCEL.EXE', 'POWERPNT.EXE', 'OUTLOOK.EXE']) b.file(n, b.logn(40 * MB, 0.4), 20);
      })));
      b.dir('Microsoft Visual Studio', () => b.dir('2022', () => b.dir('Community', () => {
        for (const sub of ['Common7', 'MSBuild', 'VC', 'DIA SDK', 'Team Tools', 'Xml'])
          b.dir(sub, () => {
            for (let k = 0; k < 8; k++) b.dir(`${word()}${k}`, () => b.files(160, (i) => `${word()}${i}.${b.pick(['dll', 'dll', 'xml', 'targets', 'h', 'lib'])}`, 120 * KB, 2, 30, 500));
          });
      })), 60);
      b.dir('Adobe', () => b.dir('Adobe Photoshop 2025', () => {
        b.file('Photoshop.exe', 260 * MB, 50);
        b.dir('Required', () => b.files(900, (i) => `${word()}_${i}.${b.pick(['dll', 'dat', 'png', 'xml'])}`, 1.4 * MB, 1.8, 50, 300));
        b.dir('Locales', () => b.files(400, (i) => `res_${i}.dat`, 500 * KB, 1.2, 50, 300));
      }));
      b.dir('NVIDIA Corporation', () => {
        b.dir('NVIDIA App', () => b.files(400, (i) => `${word()}${i}.${b.pick(['dll', 'js', 'png', 'json'])}`, 900 * KB, 1.8, 5, 60));
        b.dir('Installer2', () => b.files(60, (i) => `pkg_${i}.7z`, 30 * MB, 1, 30, 200));
      });
      b.dir('Google', () => b.dir('Chrome', () => b.dir('Application', () => {
        b.file('chrome.exe', 3 * MB, 3);
        b.dir('131.0.6778.86', () => b.files(220, (i) => `${word()}${i}.${b.pick(['dll', 'pak', 'json'])}`, 1 * MB, 1.8, 3, 3));
      })));
      b.dir('Docker', () => b.dir('Docker', () => {
        b.dir('resources', () => {
          b.file('docker-desktop.iso', 1.1 * GB, 40);
          b.files(120, (i) => `${word()}${i}.${b.pick(['exe', 'dll', 'json'])}`, 8 * MB, 1.5, 40, 40);
        });
      }));
      b.dir('WindowsApps', () => {
        for (let k = 0; k < 40; k++) b.dir(`Microsoft.${word()}${k}_8wekyb3d8bbwe`, () => b.files(b.int(20, 120), (i) => `${word()}${i}.${b.pick(['dll', 'png', 'xml', 'exe', 'pri'])}`, 400 * KB, 2, 20, 400));
      });
    }, 30);

    b.dir('Program Files (x86)', () => {
      b.dir('Steam', () => {
        b.file('steam.exe', 4.2 * MB, 2);
        b.dir('appcache', () => b.files(800, (i) => `app_${i}.vdf`, 400 * KB, 2.2, 0, 30));
        b.dir('logs', () => b.files(120, (i) => `${word()}_log_${i}.txt`, 200 * KB, 1.5, 0, 60));
        b.dir('package', () => b.files(80, (i) => `steam_client_${i}.zip`, 6 * MB, 1.2, 2, 30));
      });
      b.dir('Microsoft', () => b.dir('Edge', () => b.dir('Application', () => b.files(260, (i) => `${word()}${i}.${b.pick(['dll', 'pak'])}`, 1.4 * MB, 1.8, 4, 10))));
      b.dir('Windows Kits', () => b.dir('10', () => {
        b.dir('Include', () => {
          for (const sub of ['ucrt', 'um', 'shared', 'winrt', 'cppwinrt']) b.dir(sub, () => b.files(1100, (i) => `${word()}${i}.h`, 40 * KB, 1.6, 200, 600));
        });
        b.dir('Lib', () => b.files(800, (i) => `${word()}${i}.lib`, 2 * MB, 1.6, 200, 600));
        b.dir('Debuggers', () => b.files(400, (i) => `${word()}${i}.${b.pick(['dll', 'exe'])}`, 1.4 * MB, 1.5, 200, 600));
      }), 300);
    }, 30);

    b.dir('ProgramData', () => {
      b.dir('Package Cache', () => {
        for (let k = 0; k < 60; k++) b.dir(`{${b.hex(8).toUpperCase()}-${b.hex(4).toUpperCase()}}`, () => b.files(b.int(1, 4), (i) => `${word()}_${i}.${b.pick(['msi', 'cab', 'exe'])}`, 20 * MB, 1.5, 60, 900));
      });
      b.dir('Microsoft', () => {
        b.dir('Windows Defender', () => b.dir('Definition Updates', () => b.files(30, (i) => `mpas${i}.vdm`, 60 * MB, 0.8, 0, 7)));
        b.dir('Search', () => b.dir('Data', () => b.file('Windows.edb', 1.6 * GB, 0)));
      });
      b.dir('NVIDIA Corporation', () => b.files(200, (i) => `log_${i}.log`, 400 * KB, 1.5, 0, 90));
    }, 30);

    b.dir('System Volume Information', () => {}, 2);

    b.dir('Users', () => {
      b.dir('Administrator', () => {
        b.dir('Downloads', () => {
          for (let i = 0; i < 6; i++) b.file(`mod_data_${String(i).padStart(3, '0')}.cpk`, 5.6 * GB + b.r() * 0.9 * GB, b.age(3, 60));
          b.file('patch_extra.cpk', 2.2 * GB, 9);
          b.file('Win11_24H2_Spanish_x64.iso', 5.9 * GB, 85);
          b.file('ubuntu-24.04.1-desktop-amd64.iso', 5.7 * GB, 140);
          b.file('VirtualBox-7.1.4-Win.exe', 118 * MB, 120);
          b.file('VSCodeUserSetup-x64-1.95.exe', 98 * MB, 40);
          b.file('backup_fotos_2023.zip', 3.4 * GB, 300);
          b.files(14, (i) => `video_${i}.mp4`, 300 * MB, 1.2, 1, 400);
          b.files(120, (i) => `${b.pick(['factura', 'documento', 'manual', 'informe', 'scan'])}_${i}.${b.pick(['pdf', 'pdf', 'docx', 'xlsx'])}`, 900 * KB, 1.3, 1, 700);
          b.files(80, (i) => `${b.pick(['setup', 'installer', 'driver', 'tool'])}_${i}.${b.pick(['exe', 'msi', 'zip'])}`, 25 * MB, 1.6, 1, 900);
          b.files(25, (i) => `descarga_${i}.crdownload`, 50 * MB, 1.5, 0, 3);
        }, 1);
        b.dir('Videos', () => {
          b.dir('Capturas', () => b.files(30, (i) => `Grabación ${i}.mp4`, 120 * MB, 1, 0, 300));
          b.dir('Películas', () => b.files(5, (i) => `pelicula_${i}.mkv`, 2.2 * GB, 0.4, 100, 1500));
        }, 5);
        b.dir('Pictures', () => {
          for (const y of [2019, 2020, 2021, 2022, 2023, 2024, 2025]) {
            b.dir(String(y), () => {
              for (let m = 1; m <= 12; m++) b.dir(`${y}-${String(m).padStart(2, '0')}`, () => b.files(b.int(10, 60), (i) => `IMG_${y}${String(m).padStart(2, '0')}_${String(i).padStart(4, '0')}.${b.pick(['jpg', 'jpg', 'jpg', 'heic', 'png'])}`, 2.8 * MB, 0.5, (2026 - y) * 365 - m * 30, (2026 - y) * 365 - m * 30 + 30), (2026 - y) * 365);
            }, (2026 - y) * 365);
          }
          b.dir('Screenshots', () => b.files(400, (i) => `Captura de pantalla ${i}.png`, 700 * KB, 0.8, 0, 500));
        }, 10);
        b.dir('Documents', () => {
          b.dir('Proyectos', () => {
            for (const p of ['canopy', 'web-blog', 'scripts', 'tesis', 'bot-discord', 'emulador']) {
              b.dir(p, () => {
                b.dir('src', () => b.files(b.int(40, 300), (i) => `${word()}_${i}.${b.pick(['rs', 'ts', 'js', 'py', 'json', 'css'])}`, 8 * KB, 1.4, 1, 600));
                b.dir('node_modules', () => {
                  for (let k = 0; k < 60; k++) b.dir(`${word()}-${k}`, () => b.files(b.int(5, 40), (i) => `${word()}${i}.${b.pick(['js', 'js', 'json', 'md', 'ts'])}`, 6 * KB, 1.5, 30, 600));
                });
                b.dir('target', () => b.files(b.int(50, 200), (i) => `${word()}-${b.hex(16)}.${b.pick(['rlib', 'rmeta', 'd', 'o', 'pdb'])}`, 0.6 * MB, 2, 1, 60));
              }, 10);
            }
          });
          b.files(300, (i) => `${b.pick(['Contrato', 'Notas', 'Presupuesto', 'Informe', 'Carta'])} ${i}.${b.pick(['docx', 'pdf', 'xlsx', 'txt', 'md'])}`, 300 * KB, 1.5, 1, 2500);
          b.dir('Mis juegos', () => b.files(200, (i) => `save_${i}.dat`, 2 * MB, 1.5, 1, 800));
        }, 3);
        b.dir('Music', () => {
          for (let a = 0; a < 18; a++) b.dir(`Artista ${a + 1}`, () => {
            for (let al = 0; al < b.int(1, 4); al++) b.dir(`Álbum ${al + 1}`, () => b.files(b.int(8, 16), (i) => `${String(i + 1).padStart(2, '0')} Canción.${b.pick(['mp3', 'mp3', 'flac'])}`, 9 * MB, 0.6, 400, 3000), 1500);
          }, 1500);
        }, 400);
        b.dir('Desktop', () => {
          b.files(25, (i) => `${b.pick(['Acceso', 'Nota', 'Lista'])} ${i}.${b.pick(['lnk', 'txt', 'png', 'url'])}`, 4 * KB, 2, 0, 400);
          b.file('máquina-virtual.vhdx', 7.5 * GB, 2);
        }, 0.5);
        b.dir('AppData', () => {
          b.dir('Local', () => {
            b.dir('Google', () => b.dir('Chrome', () => b.dir('User Data', () => b.dir('Default', () => {
              b.dir('Cache', () => b.dir('Cache_Data', () => b.files(6000, (i) => `f_${i.toString(16).padStart(6, '0')}`, 18 * KB, 1.8, 0, 40)), 0);
              b.dir('Code Cache', () => b.dir('js', () => b.files(2500, () => `${b.hex(16)}_0`, 12 * KB, 1.6, 0, 60)), 0);
              b.dir('IndexedDB', () => b.files(300, (i) => `${i}.ldb`, 400 * KB, 1.8, 0, 200));
              b.file('History', 40 * MB, 0);
            }))));
            b.dir('Microsoft', () => {
              b.dir('Edge', () => b.dir('User Data', () => b.dir('Default', () => b.dir('Cache', () => b.files(2500, (i) => `f_${i.toString(16).padStart(6, '0')}`, 14 * KB, 1.8, 0, 90)))));
              b.dir('Windows', () => {
                b.dir('Explorer', () => b.files(30, (i) => `thumbcache_${i}.db`, 30 * MB, 1.5, 0, 30));
                b.dir('INetCache', () => b.files(1500, (i) => `${b.hex(8)}_${i}.${b.pick(['js', 'png', 'gif', 'htm'])}`, 15 * KB, 1.8, 0, 300));
              });
            });
            b.dir('Temp', () => {
              b.files(3500, (i) => `${b.pick(['tmp', '~DF', 'msi'])}${b.hex(4).toUpperCase()}${i}.tmp`, 30 * KB, 2.2, 0, 300);
              for (let k = 0; k < 25; k++) b.dir(`${b.hex(8)}-${b.hex(4)}`, () => b.files(b.int(5, 80), (i) => `${word()}${i}.${b.pick(['dll', 'tmp', 'log', 'cab'])}`, 300 * KB, 2, 0, 200));
            }, 0);
            b.dir('Packages', () => {
              for (let k = 0; k < 120; k++) b.dir(`Microsoft.${word()}${k}_8wekyb3d8bbwe`, () => {
                b.dir('LocalState', () => b.files(b.int(5, 50), (i) => `${word()}${i}.${b.pick(['dat', 'json', 'db', 'png'])}`, 20 * KB, 2, 0, 400));
                b.dir('AC', () => b.files(b.int(2, 30), (i) => `${b.hex(8)}${i}.tmp`, 10 * KB, 1.8, 0, 400));
              });
            });
            b.dir('NVIDIA', () => {
              b.dir('DXCache', () => b.files(1200, (i) => `${b.hex(12)}_${i}.nvph`, 400 * KB, 1.5, 0, 90));
              b.dir('GLCache', () => b.files(400, (i) => `${b.hex(12)}_${i}.toc`, 200 * KB, 1.5, 0, 90));
            });
            b.dir('D3DSCache', () => b.files(300, (i) => `${b.hex(16)}_${i}.idx`, 1 * MB, 1.8, 0, 60));
            b.dir('npm-cache', () => b.dir('_cacache', () => {
              for (const sub of ['content-v2', 'index-v5']) b.dir(sub, () => {
                for (let k = 0; k < 64; k++) b.dir(b.hex(2), () => b.files(b.int(20, 90), () => b.hex(40), 30 * KB, 2, 1, 500));
              });
            }));
            b.dir('Docker', () => b.dir('wsl', () => b.dir('disk', () => b.file('docker_data.vhdx', 18.6 * GB, 1))), 1);
            b.dir('Programs', () => b.dir('Microsoft VS Code', () => b.files(600, (i) => `${word()}${i}.${b.pick(['js', 'dll', 'json', 'node'])}`, 400 * KB, 2, 10, 40)));
          }, 0);
          b.dir('Roaming', () => {
            b.dir('Code', () => {
              b.dir('User', () => b.dir('workspaceStorage', () => {
                for (let k = 0; k < 40; k++) b.dir(b.hex(32), () => b.files(b.int(2, 10), (i) => `state_${i}.vscdb`, 200 * KB, 2, 0, 400));
              }));
              b.dir('CachedData', () => b.files(400, (i) => `${b.hex(10)}_${i}.code`, 300 * KB, 1.8, 0, 60));
            });
            b.dir('discord', () => {
              b.dir('Cache', () => b.dir('Cache_Data', () => b.files(1800, (i) => `f_${i.toString(16).padStart(6, '0')}`, 25 * KB, 2, 0, 60)));
              b.dir('Code Cache', () => b.files(500, () => `${b.hex(16)}_0`, 20 * KB, 1.6, 0, 60));
            });
            b.dir('Mozilla', () => b.dir('Firefox', () => b.dir('Profiles', () => b.dir('x8f3k2.default-release', () => b.files(300, (i) => `${word()}${i}.${b.pick(['sqlite', 'json', 'db', 'lz4'])}`, 2 * MB, 2, 0, 400)))));
            b.dir('Microsoft', () => b.dir('Windows', () => b.dir('Recent', () => b.files(400, (i) => `${word()} ${i}.lnk`, 1 * KB, 0.5, 0, 400))));
          }, 1);
          b.dir('LocalLow', () => {
            b.dir('Unity', () => b.files(200, (i) => `cache_${i}.bundle`, 2 * MB, 2, 10, 600));
            b.dir('Sun', () => b.dir('Java', () => b.files(60, (i) => `${b.hex(8)}-${i}.idx`, 80 * KB, 1.5, 300, 1500)));
          }, 10);
        }, 0);
        b.dir('.cargo', () => b.dir('registry', () => {
          b.dir('cache', () => b.files(800, (i) => `${word()}-${i}.crate`, 120 * KB, 1.5, 1, 300));
          b.dir('src', () => {
            for (let k = 0; k < 150; k++) b.dir(`${word()}-0.${k}.0`, () => b.files(b.int(5, 60), (i) => `${word()}${i}.rs`, 14 * KB, 1.4, 1, 300));
          });
        }), 1);
        b.dir('.rustup', () => b.dir('toolchains', () => b.dir('stable-x86_64-pc-windows-msvc', () => {
          b.dir('lib', () => b.files(400, (i) => `lib${word()}-${b.hex(16)}.rlib`, 4 * MB, 1.8, 10, 10));
          b.dir('share', () => b.dir('doc', () => b.files(3000, (i) => `${word()}${i}.html`, 30 * KB, 1.5, 10, 10)));
        })), 10);
        b.dir('.vscode', () => b.dir('extensions', () => {
          for (let k = 0; k < 30; k++) b.dir(`${word()}.${word()}-${k}.2.1`, () => b.files(b.int(20, 150), (i) => `${word()}${i}.${b.pick(['js', 'json', 'png', 'wasm', 'md'])}`, 40 * KB, 2, 1, 200));
        }), 1);
        b.file('NTUSER.DAT', 12 * MB, 0);
      }, 0);
      b.dir('Public', () => {
        b.dir('Documents', () => b.files(20, (i) => `doc_${i}.pdf`, 1 * MB, 1, 300, 1500));
        b.dir('Desktop', () => b.files(10, (i) => `Acceso directo ${i}.lnk`, 2 * KB, 0.5, 10, 900));
      }, 300);
    }, 0);

    b.dir('Windows', () => {
      b.dir('WinSxS', () => {
        const arch = ['amd64', 'amd64', 'amd64', 'wow64', 'x86', 'msil'];
        for (let k = 0; k < 15000; k++) {
          b.dir(`${b.pick(arch)}_microsoft-windows-${word()}-${word()}_31bf3856ad364e35_10.0.19041.${b.int(1, 5000)}_none_${b.hex(16)}`, () => {
            for (let i = 0; i < 4; i++) {
              const id = b.file(`${word()}${i}.${b.pick(['dll', 'dll', 'exe', 'mui', 'manifest', 'sys'])}`, b.logn(40 * KB, 1.5), b.age(100, 1800));
              if (b.r() < 0.6) t.hardlink[id] = true;
            }
          }, 600);
        }
        b.dir('Backup', () => b.files(800, (i) => `${word()}_${i}.manifest`, 2 * KB, 0.8, 100, 1800));
      }, 30);
      b.dir('System32', () => {
        b.files(4200, (i) => `${word()}${i}.${b.pick(['dll', 'dll', 'dll', 'exe', 'mui', 'cpl', 'sys'])}`, 350 * KB, 1.5, 60, 1500);
        b.dir('DriverStore', () => b.dir('FileRepository', () => {
          for (let k = 0; k < 2200; k++) b.dir(`${word()}${k}.inf_amd64_${b.hex(16)}`, () => b.files(b.int(2, 5), (i) => `${word()}${i}.${b.pick(['sys', 'dll', 'inf', 'cat'])}`, 250 * KB, 2, 60, 1500), 600);
        }));
        b.dir('config', () => b.files(40, (i) => `${b.pick(['SYSTEM', 'SOFTWARE', 'SAM', 'SECURITY', 'DEFAULT'])}${i ? '.LOG' + i : ''}`, 12 * MB, 1.2, 0, 2));
        b.dir('LogFiles', () => b.files(300, (i) => `log_${i}.etl`, 2 * MB, 1.5, 0, 90));
      }, 30);
      b.dir('SysWOW64', () => b.files(2400, (i) => `${word()}${i}.${b.pick(['dll', 'dll', 'exe'])}`, 500 * KB, 1.5, 60, 1500), 60);
      b.dir('Installer', () => b.files(320, (i) => `${b.hex(6)}${i}.${b.pick(['msi', 'msp'])}`, 5 * MB, 1.4, 60, 2500), 60);
      b.dir('SoftwareDistribution', () => b.dir('Download', () => {
        for (let k = 0; k < 12; k++) b.dir(b.hex(32), () => b.files(b.int(2, 12), (i) => `Windows10.0-KB50${b.int(10000, 99999)}-x64_${i}.cab`, 25 * MB, 1.2, 0, 60));
      }), 5);
      b.dir('Fonts', () => b.files(1200, (i) => `${word()}${i}.ttf`, 400 * KB, 1.2, 300, 2500), 300);
      b.dir('Temp', () => b.files(400, (i) => `${b.hex(8)}${i}.tmp`, 80 * KB, 2, 0, 120), 0);
      b.dir('Logs', () => b.files(500, (i) => `${word()}_${i}.log`, 300 * KB, 1.6, 0, 300), 0);
      b.dir('assembly', () => b.dir('NativeImages_v4.0.30319_64', () => b.files(600, (i) => `${word()}.ni${i}.dll`, 3 * MB, 1.2, 100, 900)), 100);
      const csc = b.dir('CSC', () => {}, 400);
      t.unreadable[csc] = true;
      b.file('explorer.exe', 5.2 * MB, 30);
      b.file('MEMORY.DMP', 1.9 * GB, 50);
    }, 30);

    b.file('pagefile.sys', 8 * GB, 0);
    b.file('hiberfil.sys', 6.4 * GB, 0);
    b.file('swapfile.sys', 256 * MB, 0);
    b.file('DumpStack.log.tmp', 12 * KB, 0);
  }, 0);

  t.unreadable[t.find('C:\\System Volume Information')] = true;
  return t;
}

/** Árbol genérico para otras unidades / carpetas desconocidas. */
export function buildGeneric(rootPath: string, now: number, seed: number, scale: number): MockTree {
  const t = new MockTree(rootPath, now);
  const b = new Builder(t, seed);
  b.dir('', () => {
    b.dir('Copias de seguridad', () => {
      for (let y = 2019; y <= 2025; y++) b.dir(String(y), () => b.files(6, (i) => `backup_${y}_${i}.7z`, 9 * GB * scale, 0.6, (2026 - y) * 365, (2026 - y) * 365 + 200), (2026 - y) * 365);
    });
    b.dir('Series', () => {
      for (let s = 0; s < 12; s++) b.dir(`Serie ${s + 1}`, () => {
        for (let t2 = 0; t2 < b.int(1, 5); t2++) b.dir(`Temporada ${t2 + 1}`, () => b.files(b.int(6, 12), (i) => `S0${t2 + 1}E${String(i + 1).padStart(2, '0')}.mkv`, 1.4 * GB * scale, 0.5, 100, 2500));
      });
    });
    b.dir('Fotos', () => {
      for (let y = 2010; y <= 2025; y++) b.dir(String(y), () => b.files(b.int(100, 600), (i) => `DSC_${String(i).padStart(5, '0')}.${b.pick(['jpg', 'jpg', 'raw'])}`, 6 * MB * scale, 0.6, (2026 - y) * 365, (2026 - y) * 365 + 300));
    });
    b.dir('ISOs', () => b.files(20, (i) => `imagen_${i}.iso`, 4 * GB * scale, 0.5, 100, 2000));
    b.dir('Música', () => {
      for (let a = 0; a < 60; a++) b.dir(`Artista ${a + 1}`, () => b.files(b.int(10, 40), (i) => `${i + 1} pista.flac`, 30 * MB * scale, 0.4, 500, 3500));
    });
  }, 30);
  return t;
}
