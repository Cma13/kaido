<div align="center">

# 街道 · kaido

**Tus hosts SSH, a un paso. Un gestor de `~/.ssh/config` para la terminal, escrito en Rust.**

[![Licencia: Apache-2.0](https://img.shields.io/badge/licencia-Apache--2.0-7e9cd8?style=flat-square)](#licencia)
[![Rust](https://img.shields.io/badge/hecho%20con-Rust-e46876?style=flat-square&logo=rust)](https://www.rust-lang.org)
[![Versión](https://img.shields.io/badge/versi%C3%B3n-0.1.0-e6c384?style=flat-square)](https://github.com/Cma13/kaido/releases)

*春立つて まだ九日の 野山哉*
<br>
<sub>Primavera recién llegada, apenas nueve días: campos y montañas. — Matsuo Bashō</sub>

</div>

---

**kaido** lista, busca, conecta y edita los `Host` de `~/.ssh/config` sin salir de la terminal y **sin estropear el formato del fichero**.

<p align="center">
  <img src="assets/captura.png" alt="kaido en kitty con el tema Kanagawa: lista de hosts a la izquierda y detalles del host seleccionado a la derecha, con un haiku de Bashō arriba" width="900">
</p>

## 🛤️ ¿Por qué «kaido»?

**街道** (*kaidō*) significa «camino real». Así se llamaban las grandes rutas del Japón de Edo, como el Tōkaidō, que unía Edo y Kioto pasando por 53 postas (*shukuba*). Los viajeros iban de posta en posta, y kaido te lleva de host en host: cada `Host` de tu config es una parada del camino.

Por esos mismos caminos viajaba Matsuo Bashō, el poeta cuyos haikus aparecen en el banner. En 1689 recorrió a pie el norte de Japón y escribió *Oku no hosomichi* («Sendas de Oku»), su diario de viaje más famoso.

El proyecto empezó llamándose *kittyssh*, porque nació para la terminal kitty. El nombre nuevo no está atado a ninguna terminal, porque kaido quiere funcionar igual de bien en Alacritty, Ghostty o cualquier otra. Además, es corto y se escribe rápido como comando.

## ✨ Qué hace

- 🔎 **Búsqueda al instante** por alias, `HostName` o etiquetas.
- ⚡ **Conexión con `Enter`**: usa `kitten ssh` dentro de [kitty] y `ssh` en cualquier otra terminal.
- ✏️ **Alta, edición y borrado** de hosts desde un formulario, conservando comentarios, orden y sangría del fichero.
- ★ **Favoritos y etiquetas** guardados junto al propio `Host`, para que viajen con tu config.
- 🕑 **Orden por alias o por último uso.**
- 🛡️ **Copias de seguridad automáticas** antes de cada escritura.
- 🎛️ **Diálogo de ajustes** con `c`: lanzador, tema, haiku, avisos, bordes dobles o simples y kanji en los títulos, sin editar ficheros.
- 🎨 **8 temas** con vista previa en vivo: Kanagawa (por defecto), Clásico, Catppuccin Mocha, Tokyo Night, Gruvbox Dark, Nord, Dracula y Solarized Dark.
- 🌸 **Un haiku de Bashō en cada arranque**, elegido entre 147.
- 🔔 **Aviso de nuevas versiones** y actualización con `kaido update`.

## 📦 Instalación

Necesitas Rust (`cargo`); si no lo tienes, instálalo con [rustup](https://rustup.rs). Después:

```sh
curl -sSf https://raw.githubusercontent.com/Cma13/kaido/main/install.sh | sh
```

El binario se instala en `~/.local/bin` (puedes cambiarlo con `KAIDO_ROOT`). Para actualizar:

```sh
kaido update
```

## ⌨️ Teclas

| Tecla | Acción |
|:---:|---|
| `j` `k` · `↑` `↓` | Moverse por la lista |
| `Enter` | Conectar |
| `/` | Buscar por alias, `HostName` o etiquetas |
| `a` · `e` | Añadir · editar host |
| `t` | Editar etiquetas |
| `p` | Fijar o desfijar como favorito |
| `d` | Borrar (confirma con `y`) |
| `s` | Ordenar por alias o por último uso |
| `T` | Elegir tema |
| `c` | Ajustes |
| `?` | Ver todos los atajos |
| `q` | Salir |

La barra inferior solo muestra los atajos principales para que quepa en pantallas pequeñas; pulsa `?` para verlos todos.

En el formulario, `↑` `↓` y `Tab` cambian de campo, `←` `→` `Home` y `End` mueven el cursor, `Enter` guarda y `Esc` cancela. En el selector de temas, las flechas aplican cada tema en vivo, `Enter` lo guarda y `Esc` vuelve al anterior.

## 🎛️ Ajustes

Pulsa `c` para abrir el diálogo de ajustes sin tocar ningún fichero:

| Ajuste | Valores |
|---|---|
| Lanzador SSH | `auto` · `kitten` · `ssh` |
| Tema | Los 8 temas incluidos |
| Haiku en el banner | sí · no |
| Avisar de nuevas versiones | sí · no |
| Bordes dobles | sí · no (línea simple) |
| Kanji en los títulos | sí · no |

`↑` `↓` eligen el ajuste y `←` `→` o `Espacio` cambian su valor, que se aplica al momento. `Enter` lo guarda en `config.toml` y `Esc` deshace los cambios. El aviso de nuevas versiones se aplica en el siguiente arranque.

## ⚙️ Configuración

Todo es opcional y casi todo se puede cambiar desde el diálogo de ajustes (`c`). kaido lee `~/.config/kaido/config.toml`; tienes un ejemplo completo en [`examples/config.toml`](examples/config.toml).

```toml
[ssh]
launcher = "auto"   # auto · kitten · ssh

[banner]
haiku = true        # false oculta el haiku

[updates]
check = true        # false no consulta GitHub al arrancar

[ui]
double_border = true  # false usa bordes de línea simple
kanji = true          # false quita los kanji de los títulos

[keys]
connect = "enter"   # cualquier tecla se puede reasignar
```

Las etiquetas y los favoritos se guardan como un comentario justo encima del `Host`, legible por cualquier persona u otra herramienta:

```sshconfig
# kaido: tags=prod,db pinned
Host web
    HostName 10.0.0.5
```

| Qué | Dónde |
|---|---|
| Hosts | `~/.ssh/config` (o la ruta de `KAIDO_CONFIG`) |
| Ajustes y tema | `~/.config/kaido/config.toml` |
| Fecha de último uso | `~/.local/share/kaido/state.toml` |
| Copias de seguridad | Junto al config: `config.original.backup` (una vez) y hasta 10 con marca de tiempo |

Los hosts con comodines (`Host *`) y los de ficheros `Include` que no se pueden escribir se muestran como **solo lectura** (`ro`).

## 🖥️ Terminales

kaido funciona en cualquier terminal. En [kitty] aprovecha además `kitten ssh` y el protocolo de teclado mejorado. La integración con [Alacritty](https://alacritty.org) y [Ghostty](https://ghostty.org) está prevista.

## 🛠️ Desarrollo

```sh
cargo test
# Prueba con una copia para no tocar tu config real:
cp examples/ssh_config /tmp/ssh_config_prueba
KAIDO_CONFIG=/tmp/ssh_config_prueba cargo run
```

## 🙏 Créditos

- Inspirado en [lazyssh](https://github.com/Adembc/lazyssh) (Apache-2.0).
- Haikus de Matsuo Bashō, de dominio público, tomados de Wikisource.

## Licencia

[Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0).

[kitty]: https://sw.kovidgoyal.net/kitty/
