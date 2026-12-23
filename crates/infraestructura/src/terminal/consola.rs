//! Consola virtual de Windows (ConPTY): un programa cree que está en una ventana de consola,
//! pero lo que escribe llega a Codia. Aquí el código `unsafe` solo llama a Windows: cada
//! llamada recibe cadenas y objetos que siguen vivos mientras dura.
#![allow(unsafe_code)]

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString, c_void},
    io::{self, PipeReader, PipeWriter},
    os::windows::{
        ffi::OsStrExt as _,
        io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle},
    },
    path::Path,
    sync::{Mutex, PoisonError},
};

use codia_aplicacion::{Lanzamiento, TamañoTerminal};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{
            Console::{
                COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
                SetConsoleCtrlHandler,
            },
            Threading::{
                CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
                EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
                InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
                PROC_THREAD_ATTRIBUTE_JOB_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
                PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess,
                UpdateProcThreadAttribute, WaitForSingleObject,
            },
        },
    },
    core::{HSTRING, PWSTR},
};

use crate::{proceso::Grupo, windows_api::a_io};

/// De la terminal que abrió Codia: no deben influir en el proyecto.
const AJENAS: [&str; 7] = [
    "VIRTUAL_ENV",
    "VIRTUAL_ENV_PROMPT",
    "UV_PROJECT_ENVIRONMENT",
    "PYTHONHOME",
    // Con ellas, otro Claude Code se creería dentro de la conversación que abrió Codia.
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SSE_PORT",
];

struct Pseudo(HPCON);

impl Drop for Pseudo {
    fn drop(&mut self) {
        // SAFETY: la creó `CreatePseudoConsole` y solo se cierra aquí, una vez.
        unsafe { ClosePseudoConsole(self.0) };
    }
}

/// Un programa dentro de su consola.
pub struct Consola {
    /// `None` cuando el programa ya terminó.
    pseudo: Mutex<Option<Pseudo>>,
    proceso: OwnedHandle,
    /// Reúne al programa y sus descendientes, si hay que cerrarlos juntos.
    grupo: Mutex<Option<Grupo>>,
}

/// Abre el programa. Devuelve además de dónde leer lo que muestra y dónde escribirle.
pub fn abrir(
    lanzamiento: &Lanzamiento,
    tamaño: TamañoTerminal,
) -> io::Result<(Consola, PipeReader, PipeWriter)> {
    // Si quien abrió Codia ignoraba Ctrl+C, Codia y sus terminales lo heredarían.
    // SAFETY: sin función propia, solo recupera el comportamiento normal del proceso.
    _ = unsafe { SetConsoleCtrlHandler(None, false) };
    let (entrada_consola, entrada) = io::pipe()?;
    let (salida, salida_consola) = io::pipe()?;
    // SAFETY: las dos tuberías siguen abiertas; la consola guarda sus propias copias.
    let pseudo = Pseudo(unsafe {
        CreatePseudoConsole(
            coordenadas(tamaño),
            HANDLE(entrada_consola.as_raw_handle()),
            HANDLE(salida_consola.as_raw_handle()),
            0,
        )
        .map_err(|e| a_io(&e))?
    });
    let grupo = lanzamiento.con_descendientes.then(Grupo::nuevo).flatten();
    let proceso = crear_proceso(lanzamiento, &pseudo, grupo.as_ref())?;
    let consola = Consola { pseudo: Mutex::new(Some(pseudo)), proceso, grupo: Mutex::new(grupo) };
    Ok((consola, salida, entrada))
}

impl Consola {
    pub fn cambiar_tamaño(&self, tamaño: TamañoTerminal) {
        let pseudo = self.pseudo.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pseudo) = &*pseudo {
            // SAFETY: la consola sigue abierta mientras dure el cerrojo.
            let resultado = unsafe { ResizePseudoConsole(pseudo.0, coordenadas(tamaño)) };
            if let Err(error) = resultado {
                log::warn!("No se pudo cambiar el tamaño de la consola: {error}");
            }
        }
    }

    /// Espera a que el programa termine y cierra la consola, que entrega antes lo que le
    /// quedaba por mostrar. Devuelve el código de salida.
    pub fn esperar(&self) -> u32 {
        let proceso = HANDLE(self.proceso.as_raw_handle());
        let mut codigo = 0;
        // SAFETY: `proceso` sigue abierto: es de `self`.
        unsafe {
            WaitForSingleObject(proceso, INFINITE);
            if let Err(error) = GetExitCodeProcess(proceso, &mut codigo) {
                log::warn!("Sin código de salida: {error}");
            }
        }
        let pseudo = self.pseudo.lock().unwrap_or_else(PoisonError::into_inner).take();
        // Fuera del cerrojo: en algunas versiones de Windows espera a que se lea todo.
        drop(pseudo);
        codigo
    }

    /// Cierra el programa ya. Si tiene grupo, también todo lo que haya iniciado.
    pub fn cerrar(&self) {
        // Primero el programa: cerrado con su grupo parecería que acabó bien, con código 0.
        // SAFETY: `proceso` sigue abierto. Falla sin más si ya había terminado.
        _ = unsafe { TerminateProcess(HANDLE(self.proceso.as_raw_handle()), 1) };
        // Al soltar el grupo, Windows cierra a sus descendientes.
        drop(self.grupo.lock().unwrap_or_else(PoisonError::into_inner).take());
    }
}

fn coordenadas(tamaño: TamañoTerminal) -> COORD {
    let limitar = |n: u16| i16::try_from(n.max(1)).unwrap_or(i16::MAX);
    COORD { X: limitar(tamaño.columnas), Y: limitar(tamaño.filas) }
}

/// Lista de atributos con la que Windows crea un proceso.
struct Atributos(Vec<usize>);

impl Atributos {
    fn nuevos(cuantos: u32) -> io::Result<Self> {
        let mut bytes = 0;
        // SAFETY: sin lista, solo escribe en `bytes` cuánto ocupa. Siempre devuelve un error.
        _ = unsafe { InitializeProcThreadAttributeList(None, cuantos, None, &mut bytes) };
        // Números enteros para que la memoria quede alineada como pide Windows.
        let mut lista = vec![0_usize; bytes.div_ceil(size_of::<usize>())];
        let puntero = LPPROC_THREAD_ATTRIBUTE_LIST(lista.as_mut_ptr().cast());
        // SAFETY: `lista` tiene al menos los bytes que pidió la llamada anterior.
        unsafe { InitializeProcThreadAttributeList(Some(puntero), cuantos, None, &mut bytes) }?;
        Ok(Self(lista))
    }

    fn puntero(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.0.as_mut_ptr().cast())
    }

    /// `valor` debe seguir en su sitio hasta crear el proceso, salvo que sea el dato mismo.
    fn poner(&mut self, clase: u32, valor: *const c_void, bytes: usize) -> io::Result<()> {
        let lista = self.puntero();
        // SAFETY: la lista está iniciada con sitio para este atributo.
        unsafe {
            UpdateProcThreadAttribute(lista, 0, clase as usize, Some(valor), bytes, None, None)
        }?;
        Ok(())
    }
}

impl Drop for Atributos {
    fn drop(&mut self) {
        // SAFETY: se inició en `nuevos` y no se usa más.
        unsafe { DeleteProcThreadAttributeList(self.puntero()) };
    }
}

fn crear_proceso(
    lanzamiento: &Lanzamiento,
    pseudo: &Pseudo,
    grupo: Option<&Grupo>,
) -> io::Result<OwnedHandle> {
    let mut linea = linea_de_ordenes(&lanzamiento.programa, &lanzamiento.argumentos)?;
    let entorno = bloque_de_entorno(std::env::vars_os(), lanzamiento)?;
    let grupo = grupo.map(|g| HANDLE(g.identificador() as *mut c_void));

    let mut atributos = Atributos::nuevos(2)?;
    // Este atributo lleva el identificador de la consola, no un puntero a él.
    let consola = pseudo.0.0 as *const c_void;
    atributos.poner(PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, consola, size_of::<HPCON>())?;
    if let Some(grupo) = &grupo {
        // El proceso nace ya dentro del grupo: ningún descendiente puede quedar fuera.
        let puntero = std::ptr::from_ref(grupo).cast();
        atributos.poner(PROC_THREAD_ATTRIBUTE_JOB_LIST, puntero, size_of::<HANDLE>())?;
    }
    let mut inicio = STARTUPINFOEXW::default();
    inicio.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    // Con las entradas vacías, el programa usa las de la consola y no las de Codia.
    inicio.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    inicio.lpAttributeList = atributos.puntero();

    let mut datos = PROCESS_INFORMATION::default();
    // SAFETY: las cadenas y el entorno terminan en nulo; `inicio`, `atributos` y `grupo` viven
    // hasta después de la llamada. `linea` se puede modificar, como exige Windows.
    unsafe {
        CreateProcessW(
            &HSTRING::from(lanzamiento.programa.as_path()),
            Some(PWSTR(linea.as_mut_ptr())),
            None,
            None,
            false,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            Some(entorno.as_ptr().cast()),
            &HSTRING::from(lanzamiento.carpeta.as_path()),
            &raw const inicio.StartupInfo,
            &mut datos,
        )
        .map_err(|e| a_io(&e))?;
        _ = CloseHandle(datos.hThread);
        Ok(OwnedHandle::from_raw_handle(datos.hProcess.0))
    }
}

/// Une los argumentos con las reglas con las que los programas de Windows los separan.
fn linea_de_ordenes(programa: &Path, argumentos: &[OsString]) -> io::Result<Vec<u16>> {
    const COMILLA: u16 = b'"' as u16;
    const BARRA: u16 = b'\\' as u16;
    let mut linea = vec![COMILLA];
    linea.extend(programa.as_os_str().encode_wide());
    linea.push(COMILLA);
    for argumento in argumentos {
        linea.extend([u16::from(b' '), COMILLA]);
        let mut barras = 0;
        for letra in argumento.encode_wide() {
            if letra == COMILLA {
                // Una barra delante de unas comillas las convierte en texto.
                linea.extend(std::iter::repeat_n(BARRA, barras + 1));
            }
            barras = if letra == BARRA { barras + 1 } else { 0 };
            linea.push(letra);
        }
        linea.extend(std::iter::repeat_n(BARRA, barras));
        linea.push(COMILLA);
    }
    terminar(linea)
}

/// Variables de Codia con los cambios que pide el lanzamiento.
fn bloque_de_entorno(
    actuales: impl Iterator<Item = (OsString, OsString)>,
    lanzamiento: &Lanzamiento,
) -> io::Result<Vec<u16>> {
    // Windows no distingue mayúsculas en los nombres y los quiere ordenados.
    let clave = |nombre: &OsStr| nombre.to_ascii_uppercase();
    let mut variables: BTreeMap<OsString, (OsString, OsString)> =
        actuales.map(|(nombre, valor)| (clave(&nombre), (nombre, valor))).collect();
    let mut poner = |nombre: &str, valor: OsString| {
        variables.insert(clave(nombre.as_ref()), (nombre.into(), valor));
    };
    poner("COLORTERM", "truecolor".into());
    poner("TERM_PROGRAM", "Codia".into());
    for ajena in AJENAS {
        variables.remove(OsStr::new(ajena));
    }
    if !lanzamiento.rutas.is_empty() {
        let path = variables.get(OsStr::new("PATH")).map(|(_, v)| v.clone()).unwrap_or_default();
        let antes = lanzamiento.rutas.iter().cloned();
        let todas = std::env::join_paths(antes.chain(std::env::split_paths(&path)));
        let todas = todas.map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        variables.insert("PATH".into(), ("PATH".into(), todas));
    }
    for (nombre, valor) in &lanzamiento.variables {
        variables.insert(clave(nombre.as_ref()), (nombre.into(), valor.into()));
    }
    let mut bloque = vec![];
    for (nombre, valor) in variables.values() {
        let mut variable: Vec<u16> = nombre.encode_wide().collect();
        variable.push(u16::from(b'='));
        variable.extend(valor.encode_wide());
        bloque.extend(terminar(variable)?);
    }
    bloque.push(0);
    Ok(bloque)
}

/// Agrega el nulo final. Uno en medio cortaría el texto sin avisar.
fn terminar(mut texto: Vec<u16>) -> io::Result<Vec<u16>> {
    if texto.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    texto.push(0);
    Ok(texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn lanzamiento() -> Lanzamiento {
        Lanzamiento {
            programa: r"C:\Program Files\x.exe".into(),
            argumentos: vec![],
            carpeta: r"C:\".into(),
            variables: vec![("path_extra".into(), "ñ".into()), ("Tema".into(), "nuevo".into())],
            rutas: vec![r"C:\p\.venv\Scripts".into()],
            con_descendientes: false,
        }
    }

    #[test]
    fn protege_los_argumentos_especiales() {
        let argumentos = ["a b", r#"di "hola""#, r"C:\x\", r#"\""#, "", "a&b|c>d;%PATH%"];
        let linea =
            linea_de_ordenes(&lanzamiento().programa, &argumentos.map(OsString::from)).unwrap();
        let esperada = concat!(
            r#""C:\Program Files\x.exe" "a b" "di \"hola\"" "C:\x\\" "\\\"" """#,
            r#" "a&b|c>d;%PATH%""#,
            "\0"
        );
        assert_eq!(String::from_utf16(&linea).unwrap(), esperada);
        assert!(linea_de_ordenes(Path::new("x"), &["a\0b".into()]).is_err());
    }

    #[test]
    fn el_entorno_lleva_solo_lo_que_debe() {
        let actuales = [
            ("Path", r"C:\Windows"),
            ("tema", "viejo"),
            ("virtual_env", r"C:\otro"),
            ("PYTHONHOME", "x"),
        ]
        .map(|(n, v)| (n.into(), v.into()));
        let bloque = bloque_de_entorno(actuales.into_iter(), &lanzamiento()).unwrap();
        let texto = String::from_utf16(&bloque).unwrap();
        assert!(texto.ends_with("\0\0"));
        let variables: Vec<_> = texto.trim_end_matches('\0').split('\0').collect();
        let esperadas = [
            "COLORTERM=truecolor",
            r"PATH=C:\p\.venv\Scripts;C:\Windows",
            "path_extra=ñ",
            "Tema=nuevo",
            "TERM_PROGRAM=Codia",
        ];
        assert_eq!(variables, esperadas);
    }
}
