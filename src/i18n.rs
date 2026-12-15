//! Interface language: Portuguese (source strings), English and Spanish.
//! `t("texto")` returns the text in the current language; strings without a
//! translation fall back to the Portuguese original.
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang { Pt, En, Es }

static CURRENT: AtomicU8 = AtomicU8::new(0);

#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

/// Language of the Windows UI (Portuguese / Spanish; anything else -> English).
pub fn system_lang() -> Lang {
    match unsafe { GetUserDefaultUILanguage() } & 0x3FF {
        0x16 => Lang::Pt,
        0x0A => Lang::Es,
        _ => Lang::En,
    }
}

pub fn set(l: Lang) {
    CURRENT.store(match l { Lang::Pt => 0, Lang::En => 1, Lang::Es => 2 }, Ordering::Relaxed);
}

pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) { 1 => Lang::En, 2 => Lang::Es, _ => Lang::Pt }
}

pub fn t(pt: &'static str) -> &'static str {
    let lang = current();
    if lang == Lang::Pt { return pt; }
    match TABLE.iter().find(|e| e.0 == pt) {
        Some(e) => if lang == Lang::En { e.1 } else { e.2 },
        None => pt,
    }
}

/// Translate a runtime string if it is exactly one of the known texts.
pub fn tr(s: &str) -> Option<&'static str> {
    let lang = current();
    if lang == Lang::Pt { return None; }
    TABLE.iter().find(|e| e.0 == s).map(|e| if lang == Lang::En { e.1 } else { e.2 })
}

/// (Português, English, Español)
const TABLE: &[(&str, &str, &str)] = &[
    // main panel
    ("Dispositivos", "Devices", "Dispositivos"),
    ("Nenhum dispositivo compatível encontrado ainda.", "No compatible devices found yet.", "Aún no hay dispositivos compatibles."),
    ("Conectados", "Connected", "Conectados"),
    ("Desconectados", "Disconnected", "Desconectados"),
    ("Desconectado", "Disconnected", "Desconectado"),
    ("Carregando", "Charging", "Cargando"),
    ("visto às", "seen at", "visto a las"),
    ("último", "last", "último"),
    ("às", "at", "a las"),
    ("Lendo…", "Reading…", "Leyendo…"),
    ("Sem resposta (desligado ou dormindo)", "No response (off or asleep)", "Sin respuesta (apagado o en reposo)"),
    ("Atualizando…", "Updating…", "Actualizando…"),
    ("Lendo dispositivos…", "Reading devices…", "Leyendo dispositivos…"),
    ("Atualizado às", "Updated at", "Actualizado a las"),
    ("Receptor 2.4 GHz", "2.4 GHz receiver", "Receptor 2.4 GHz"),
    // tray
    ("sem resposta", "no response", "sin respuesta"),
    ("desconectado", "disconnected", "desconectado"),
    ("Nenhum dispositivo conectado", "No device connected", "Ningún dispositivo conectado"),
    ("Bateria baixa", "Low battery", "Batería baja"),
    ("Atualizar agora", "Refresh now", "Actualizar ahora"),
    ("Configurações", "Settings", "Configuración"),
    ("Sair", "Exit", "Salir"),
    // headset
    ("Lendo ajustes do fone…", "Reading headset settings…", "Leyendo ajustes de los auriculares…"),
    ("Fone desconectado ou indisponível.", "Headset disconnected or unavailable.", "Auriculares desconectados o no disponibles."),
    ("Equalizador", "Equalizer", "Ecualizador"),
    ("Padrão", "Default", "Estándar"),
    ("Graves", "Bass", "Graves"),
    ("Baixos", "Low", "Bajos"),
    ("Médios", "Mid", "Medios"),
    ("Altos", "High", "Altos"),
    ("Agudos", "Treble", "Agudos"),
    ("Modo", "Mode", "Modo"),
    ("Música", "Music", "Música"),
    ("Personalizar", "Custom", "Personalizar"),
    ("Volume+: todas as faixas no máximo. Pode distorcer.", "Volume+: every band at max. May distort.", "Volume+: todas las bandas al máximo. Puede distorsionar."),
    ("Música: graves e agudos realçados.", "Music: boosted bass and treble.", "Música: graves y agudos realzados."),
    ("Arraste as barras para ajustar", "Drag the bars to adjust", "Arrastra las barras para ajustar"),
    ("Restaurar", "Reset", "Restablecer"),
    ("Escolha Personalizar para ajustar o EQ", "Choose Custom to edit the EQ", "Elige Personalizar para ajustar el EQ"),
    ("Microfone", "Microphone", "Micrófono"),
    ("Ouvir a própria voz", "Hear my own voice", "Escuchar mi voz"),
    ("Microfone mudo", "Mute microphone", "Silenciar micrófono"),
    // mouse
    ("Nível", "Level", "Nivel"),
    ("Taxa de atualização (Hz)", "Polling rate (Hz)", "Tasa de sondeo (Hz)"),
    ("Altura de levantamento", "Lift-off distance", "Distancia de levantamiento"),
    ("Energia", "Power", "Energía"),
    ("Dormir após", "Sleep after", "Suspender tras"),
    ("Acordar ao mover", "Wake on movement", "Despertar al mover"),
    ("Apagar a luz em movimento", "Lights off while moving", "Apagar luz en movimiento"),
    ("Iluminação", "Lighting", "Iluminación"),
    ("Efeito", "Effect", "Efecto"),
    ("Cor", "Color", "Color"),
    ("Desconhecido", "Unknown", "Desconocido"),
    ("Desligado", "Off", "Apagado"),
    ("Fixo", "Static", "Fijo"),
    ("Espectro", "Spectrum", "Espectro"),
    ("Respiração em cadeia", "Chasing breath", "Respiración en cadena"),
    ("Fluxo colorido", "Color flow", "Flujo de color"),
    ("Respiração", "Breathing", "Respiración"),
    ("Onda", "Wave", "Onda"),
    ("Chuva de meteoros", "Meteor shower", "Lluvia de meteoros"),
    ("Sobreposição", "Overlay", "Superposición"),
    ("Estrelas", "Stars", "Estrellas"),
    ("Explosão", "Explosion", "Explosión"),
    // keyboard page
    ("Lendo o teclado…", "Reading the keyboard…", "Leyendo el teclado…"),
    ("O teclado está dormindo.", "The keyboard is asleep.", "El teclado está en reposo."),
    ("Aperte qualquer tecla no FUN60 para continuar.", "Press any key on the FUN60 to continue.", "Pulsa cualquier tecla del FUN60 para continuar."),
    ("Não foi possível ler o teclado.", "Couldn't read the keyboard.", "No se pudo leer el teclado."),
    ("Tentar de novo", "Try again", "Reintentar"),
    ("Camada Fn: escolha uma tecla", "Fn layer: pick a key", "Capa Fn: elige una tecla"),
    ("Confirmar?", "Confirm?", "¿Confirmar?"),
    ("Restaurar tudo", "Reset all", "Restablecer todo"),
    ("Pressione a tecla ou atalho…", "Press the key or shortcut…", "Pulsa la tecla o atajo…"),
    ("Nenhuma", "None", "Ninguna"),
    ("Cancelar gravação", "Cancel recording", "Cancelar grabación"),
    ("Gravar tecla ou atalho", "Record key or shortcut", "Grabar tecla o atajo"),
    ("Ou escolha uma tecla de navegação:", "Or pick a navigation key:", "O elige una tecla de navegación:"),
    ("WASD como setas (Fn + W A S D)", "WASD as arrows (Fn + W A S D)", "WASD como flechas (Fn + W A S D)"),
    ("Brilho", "Brightness", "Brillo"),
    ("Velocidade", "Speed", "Velocidad"),
    ("Teclado dormindo: aperte uma tecla para aplicar", "Keyboard asleep: press a key to apply", "Teclado en reposo: pulsa una tecla para aplicar"),
    ("Não foi possível salvar no teclado.", "Couldn't save to the keyboard.", "No se pudo guardar en el teclado."),
    ("Espaço", "Space", "Espacio"),
    ("Tecla", "Key", "Tecla"),
    ("Mídia", "Media", "Multimedia"),
    ("Próxima", "Next", "Siguiente"),
    ("Anterior", "Previous", "Anterior"),
    ("Parar", "Stop", "Detener"),
    ("Mudo", "Mute", "Silencio"),
    ("Volume −", "Volume −", "Volumen −"),
    ("Volume +", "Volume +", "Volumen +"),
    ("Player", "Player", "Reproductor"),
    ("Sistema", "System", "Sistema"),
    ("Calculadora", "Calculator", "Calculadora"),
    ("Meu PC", "This PC", "Este equipo"),
    ("E-mail", "Mail", "Correo"),
    ("Navegador", "Browser", "Navegador"),
    ("Pesquisar", "Search", "Buscar"),
    ("Bloquear PC", "Lock PC", "Bloquear PC"),
    ("Área de trab.", "Desktop", "Escritorio"),
    ("Explorador", "Explorer", "Explorador"),
    ("Ger. tarefas", "Task Manager", "Admin. tareas"),
    ("Brilho tela −", "Screen −", "Brillo pant. −"),
    ("Brilho tela +", "Screen +", "Brillo pant. +"),
    ("Suspender", "Sleep", "Suspender"),
    ("Trava Win", "Win lock", "Bloqueo Win"),
    ("Luz", "Light", "Luz"),
    ("Próx. efeito", "Next effect", "Sig. efecto"),
    ("Brilho +", "Brightness +", "Brillo +"),
    ("Brilho −", "Brightness −", "Brillo −"),
    ("Velocidade +", "Speed +", "Velocidad +"),
    ("Velocidade −", "Speed −", "Velocidad −"),
    ("Cor ▶", "Color ▶", "Color ▶"),
    ("Cor ◀", "Color ◀", "Color ◀"),
    ("Conexão", "Connection", "Conexión"),
    ("Cabo USB", "USB cable", "Cable USB"),
    ("Perfil", "Profile", "Perfil"),
    ("Perfil 1", "Profile 1", "Perfil 1"),
    ("Perfil 2", "Profile 2", "Perfil 2"),
    ("Perfil 3", "Profile 3", "Perfil 3"),
    ("Perfil 4", "Profile 4", "Perfil 4"),
    ("Próx. perfil", "Next profile", "Sig. perfil"),
    ("Ctrl dir.", "Right Ctrl", "Ctrl der."),
    ("Shift dir.", "Right Shift", "Shift der."),
    ("Alt dir.", "Right Alt", "Alt der."),
    ("Win dir.", "Right Win", "Win der."),
    ("Função do teclado", "Keyboard function", "Función del teclado"),
    ("Meteoro", "Meteor", "Meteoro"),
    ("Ondulação", "Ripple", "Ondulación"),
    ("Trem", "Train", "Tren"),
    ("Chuva", "Rain", "Lluvia"),
    ("Convergência", "Converge", "Convergencia"),
    ("Serpente", "Snake", "Serpiente"),
    ("Gotas", "Raindrops", "Gotas"),
    ("Reativo", "Reactive", "Reactivo"),
    ("Onda senoidal", "Sine wave", "Onda senoidal"),
    ("Caleidoscópio", "Kaleidoscope", "Caleidoscopio"),
    ("Onda em linha", "Line wave", "Onda lineal"),
    ("Onda circular", "Circular wave", "Onda circular"),
    ("Deslumbrante", "Dazzle", "Deslumbrante"),
    ("Reativo inverso", "Reverse reactive", "Reactivo inverso"),
    ("Fogos de artifício", "Fireworks", "Fuegos artificiales"),
    ("Outro", "Other", "Otro"),
    // gamepad page (8BitDo)
    ("Conectado · sem leitura de bateria", "Connected · no battery reading", "Conectado · sin lectura de batería"),
    ("conectado", "connected", "conectado"),
    ("Lendo o controle…", "Reading the controller…", "Leyendo el mando…"),
    ("Ele fica pausado por alguns segundos.", "It pauses for a few seconds.", "Se pausa unos segundos."),
    ("Controle não encontrado.", "Controller not found.", "Mando no encontrado."),
    ("Ligue-o (cabo ou receptor) e tente de novo.", "Turn it on (cable or receiver) and try again.", "Enciéndelo (cable o receptor) e inténtalo de nuevo."),
    ("Não foi possível ler o controle.", "Could not read the controller.", "No se pudo leer el mando."),
    ("Gravando no controle…", "Saving to the controller…", "Guardando en el mando…"),
    ("Não foi possível salvar no controle.", "Could not save to the controller.", "No se pudo guardar en el mando."),
    ("escolha um botão", "pick a button", "elige un botón"),
    ("Gatilho esquerdo (LT)", "Left trigger (LT)", "Gatillo izquierdo (LT)"),
    ("Gatilho direito (RT)", "Right trigger (RT)", "Gatillo derecho (RT)"),
    ("Analógico esquerdo", "Left stick", "Stick izquierdo"),
    ("Analógico direito", "Right stick", "Stick derecho"),
    ("Gatilhos · zona morta e curso", "Triggers · dead zone and travel", "Gatillos · zona muerta y recorrido"),
    ("Analógicos · zona morta e alcance", "Sticks · dead zone and range", "Sticks · zona muerta y alcance"),
    ("Vibração", "Vibration", "Vibración"),
    ("Esquerda", "Left", "Izquierda"),
    ("Direita", "Right", "Derecha"),
    ("Off", "Off", "Off"),
    // settings page
    ("Geral", "General", "General"),
    ("Iniciar com o Windows", "Start with Windows", "Iniciar con Windows"),
    ("Idioma", "Language", "Idioma"),
    ("Automático", "Automatic", "Automático"),
    ("Verificar bateria a cada", "Check battery every", "Comprobar batería cada"),
    ("Aviso de bateria baixa", "Low battery alert", "Aviso de batería baja"),
    ("Mostrar desconectados", "Show disconnected devices", "Mostrar desconectados"),
    ("Sobre", "About", "Acerca de"),
    ("Versão", "Version", "Versión"),
    ("Abrir pasta de instalação", "Open install folder", "Abrir carpeta de instalación"),
];
