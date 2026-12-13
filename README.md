# Peripherals Lobby

> [!WARNING]
> **Use por sua conta e risco.** Este projeto conversa com o firmware dos periféricos usando
> protocolos **não oficiais**, obtidos por engenharia reversa (código do driver do fabricante,
> captura de tráfego USB e testes). Ele **grava configurações diretamente na memória dos
> dispositivos** (EQ do headset, DPI/polling do mouse, camada Fn e LED do teclado).
>
> - Um comando errado pode deixar o dispositivo com uma configuração indesejada, que talvez só se
>   desfaça com o software original ou com um reset de fábrica.
> - Atualizações de firmware podem mudar os protocolos sem aviso.
> - As ferramentas de diagnóstico (`probe.exe`, `pstune.exe`) têm comandos que **gravam** no
>   dispositivo (veja [Como usar](#como-usar)).
> - Projeto independente, **sem afiliação** com Sony, MonsGeek/Akko, Solakaka ou Delux. Marcas
>   pertencem aos respectivos donos.
> - Sem garantia de qualquer tipo.

App de bandeja para Windows que mostra a **bateria de vários periféricos sem fio num único ícone** e
reúne num só painel as **configurações** que normalmente exigem um app diferente por fabricante.
Resolve o incômodo de abrir três softwares só para saber quanto de bateria resta em mouse, teclado e
headset.

![Plataforma](https://img.shields.io/badge/plataforma-Windows-0078D6) ![Linguagem](https://img.shields.io/badge/Rust-sem%20depend%C3%AAncias-orange)

---

## Funcionalidades principais

- **Um ícone na bandeja** com uma "pílula" de nível por dispositivo conectado (verde/amarelo/vermelho,
  azul carregando); tooltip com os valores.
- **Painel "Dispositivos"** (estilo PlayStation Link): conectados/desconectados, último valor lido,
  estado **Cabo USB · Carregando**, remoção de dispositivos antigos.
- **Detecção automática** ao conectar/desconectar (em qualquer porta) e ao voltar da suspensão; nova
  leitura a cada intervalo configurável.
- **Aviso de bateria baixa** (notificação do Windows).
- **Páginas de configuração por dispositivo:**
  - **PULSE Elite:** presets de EQ (incl. *Volume+* e *Música*), EQ de 5 bandas no modo
    *Personalizar*, retorno da própria voz (sidetone), mudo do microfone.
  - **Solakaka E9 Pro:** DPI (6 níveis), polling 125–8000 Hz, altura de levantamento, angle snap,
    motion sync, ripple control, energia e efeitos de LED.
  - **MonsGeek/Akko FUN60:** remapeamento da **camada Fn** (gravar tecla/atalho, mídia, sistema,
    iluminação, conexão, perfil, setas, *WASD como setas*, restaurar de fábrica) e efeitos de LED
    prontos com brilho/velocidade.
- **Idiomas:** português, inglês e espanhol (segue o idioma do Windows ou escolha manual).
- **Configurações:** iniciar com o Windows, mostrar desconectados, idioma, intervalo de leitura,
  limite do aviso de bateria.
- **Leve:** executável único (~350 KB), ~2 MB de memória privada.

### Dispositivos suportados

| Dispositivo | Conexão | Bateria | Configurações |
|---|---|---|---|
| Sony PULSE Elite | Adaptador PlayStation Link | ✅ (via driver Sony) | ✅ |
| Solakaka E9 Pro | Receptor 2.4 GHz / cabo USB | ✅ (no cabo: só "Carregando") | ✅ |
| MonsGeek/Akko FUN60 (testado: FUN60 MAX) | Receptor 2.4 GHz / cabo USB | ✅ (no cabo: só "Carregando") | ✅ |
| Mouses com receptor XCTECH `249A:5C2F` (testado: Delux M500) | Receptor 2.4 GHz | ✅ | — |

---

## Tecnologias utilizadas

- **Rust** (edição 2021), **sem crates externas** — chamadas Win32 declaradas à mão
  (`user32`, `gdi32`, `shell32`, `advapi32`, `setupapi`, `hid`, `dwmapi`, `shcore`).
- **Win32 HID** (`HidD_SetFeature`/`GetFeature`, relatórios de entrada) para mouse e teclado.
- **`sony_pslink_api.dll`** (instalada pelo *PS Link Driver* da Sony) para o PULSE Elite.
- Interface desenhada à mão: rasterizador próprio com antialiasing (`src/gfx.rs`) + texto GDI.
- **PowerShell** para o script de instalação.
- **C / MSVC 32-bit** apenas na ferramenta de captura `tools/hidspy` (opcional).

---

## Pré-requisitos e instalação

### Pré-requisitos

- **Windows 10/11 x64.**
- **Rust** (toolchain `stable-x86_64-pc-windows-msvc`) — <https://rustup.rs>.
- **Visual Studio Build Tools / Visual Studio 2022** com o workload de C++ (linker do MSVC).
- Para o **PULSE Elite**: o **PS Link Driver** da Sony instalado (o app da Sony não precisa estar aberto).
- Não há variáveis de ambiente.

### Passo a passo

```powershell
git clone https://github.com/itsSerotini/peripherals-lobby.git
cd peripherals-lobby
```

1. **Ajuste a pasta de build.** O arquivo `.cargo/config.toml` aponta o `target-dir` para um caminho
   fixo de outra máquina. Edite para um caminho seu ou remova a seção `[build]` para usar `.\target`.

2. **Compile:**

   ```powershell
   cargo build --release
   ```

3. **Copie os executáveis para `dist\`** (o instalador lê de lá):

   ```powershell
   Copy-Item <TARGET_DIR>\release\PeripheralsLobby.exe, <TARGET_DIR>\release\probe.exe, <TARGET_DIR>\release\pstune.exe .\dist\ -Force
   ```

   `<TARGET_DIR>` é a pasta definida no passo 1 (ou `.\target`).

4. **Instale e inicie:**

   ```powershell
   powershell -ExecutionPolicy Bypass -File .\install.ps1
   ```

   O script copia o app para `%LOCALAPPDATA%\Programs\PeripheralsLobby`, inicia e mostra a entrada de
   inicialização automática. Ele também encerra e remove a versão antiga (*Battery Lobby*), se existir.

> **Dica:** no Windows 11 o ícone pode ficar na área oculta da bandeja. Fixe-o em
> *Configurações → Personalização → Barra de tarefas → Outros ícones da bandeja*.

---

## Como usar

### No dia a dia

| Ação | Resultado |
|---|---|
| Passar o mouse no ícone | Tooltip com a bateria de cada dispositivo |
| Clique esquerdo | Abre o painel *Dispositivos* |
| **›** numa linha | Abre a página de configuração do dispositivo |
| **⚙** no rodapé do painel | Abre *Configurações* |
| Clique direito | Menu: *Atualizar agora*, *Configurações*, *Sair* |

As preferências ficam em `HKCU\Software\PeripheralsLobby`.

### Linha de comando do app

```powershell
PeripheralsLobby.exe --dump-icons    # gera amostras do ícone e do painel em .\icon-samples\
PeripheralsLobby.exe --e9-selftest   # reenvia ao E9 Pro os ajustes salvos e grava e9-selftest.txt
```

### Ferramentas de diagnóstico (`dist\`)

> [!CAUTION]
> Comandos marcados com ✏️ **gravam no dispositivo**.

```powershell
probe.exe [segundos] [VIDs em hex...]   # lista coleções HID e escuta relatórios (ex.: probe.exe 15 249A)
probe.exe 1 04F3 feat                   # lê feature reports do receptor do E9 Pro (somente leitura)
probe.exe kbread                        # lê id, LED e camada Fn do FUN60 (somente leitura)
probe.exe kbwired <PID hex>             # explora o teclado conectado por cabo
probe.exe kbtest                        # ✏️ regrava LED/Fn+Esc e restaura (teste)
probe.exe kbwasd                        # ✏️ testa WASD→setas e restaura
probe.exe kbone <índice> <HID>          # ✏️ grava uma tecla Fn e restaura
probe.exe 1 3151 kb <bytes hex...>      # envia um comando ao FUN60 via receptor e lê a resposta
probe.exe 1 04F3 e9 <cmd> <dados hex>   # ✏️ envia um comando ao E9 Pro

pstune.exe                              # lê todos os ajustes do PULSE Elite
pstune.exe set <req hex> <bytes hex>    # ✏️ envia um comando bruto ao PULSE Elite
```

---

## Estrutura de pastas

```text
peripherals-lobby/
├── Cargo.toml              # pacote e binários (PeripheralsLobby, probe, pstune)
├── .cargo/config.toml      # pasta de build (ajuste para a sua máquina)
├── install.ps1             # instala em %LOCALAPPDATA%\Programs\PeripheralsLobby
├── dist/                   # executáveis usados pelo instalador
├── src/
│   ├── main.rs             # bandeja, varredura periódica, threads de configuração
│   ├── devices.rs          # detecção e leitura de bateria de cada dispositivo
│   ├── flyout.rs           # painel e páginas de configuração
│   ├── pslink.rs           # PULSE Elite via sony_pslink_api.dll
│   ├── e9.rs               # protocolo do Solakaka E9 Pro
│   ├── kb.rs / kbmap.rs    # protocolo e tabelas do MonsGeek FUN60
│   ├── i18n.rs             # traduções PT/EN/ES
│   ├── settings.rs         # preferências e inicialização com o Windows
│   ├── hid.rs / win.rs     # FFI Win32 (HID, janelas, GDI, registro)
│   ├── gfx.rs / icon.rs    # rasterizador e ícone da bandeja
│   └── bin/
│       ├── probe.rs        # diagnóstico HID
│       └── pstune.rs       # diagnóstico do PULSE Elite
└── tools/
    ├── hidspy/             # proxy hid.dll (C) usado para capturar o protocolo do E9 Pro
    └── check-rename.ps1    # confere a migração Battery Lobby → Peripherals Lobby
```

---

## Contribuição e licença

### Contribuição

1. Abra uma *issue* descrevendo o dispositivo ou o problema:
   <https://github.com/itsSerotini/peripherals-lobby/issues>.
2. Para **adicionar um dispositivo**, inclua a saída de `probe.exe 15 <VID>` (VID/PID, coleções HID e
   relatórios) e como o software oficial lê a bateria, se souber.
3. Faça um fork, crie uma branch, mantenha o projeto **sem dependências externas** e envie um *pull request*.
4. Antes de enviar, compile com `cargo build --release` e revise o visual com `--dump-icons`.

[PLACEHOLDER: guia de estilo de código, testes automatizados e processo de revisão]

### Licença

[PLACEHOLDER: licença do projeto — ainda não definida; não há arquivo `LICENSE` no repositório]

---

## Pendências deste README

- **Licença:** escolher e adicionar um arquivo `LICENSE`.
- **Contribuição:** definir guia de estilo, testes e processo de revisão.
- **Build:** `.cargo/config.toml` usa um caminho fixo de máquina; considerar removê-lo do repositório.
- **Capturas de tela:** não há imagens do painel no repositório (podem ser geradas com `--dump-icons`).
