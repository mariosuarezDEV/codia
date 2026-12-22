//! Funciones de Windows sin equivalente en la biblioteca estándar. Junto con la consola
//! virtual, es el único módulo con código `unsafe`: cada llamada recibe cadenas y objetos que siguen vivos mientras dura.
#![allow(unsafe_code)]

use std::{
    fs, io,
    os::windows::fs::{FileTimesExt as _, MetadataExt as _},
    path::Path,
    ptr,
};

use windows::{
    Win32::{
        Foundation::{E_ABORT, ERROR_FILE_NOT_FOUND, HLOCAL, HWND, LocalFree},
        Security::{
            Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT, SetNamedSecurityInfoW},
            DACL_SECURITY_INFORMATION, GetSecurityDescriptorControl,
            PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SE_DACL_PROTECTED,
            UNPROTECTED_DACL_SECURITY_INFORMATION,
        },
        Storage::FileSystem::{
            FILE_ATTRIBUTE_ENCRYPTED, FILE_FLAGS_AND_ATTRIBUTES, REPLACEFILE_IGNORE_MERGE_ERRORS,
            ReplaceFileW, SetFileAttributesW,
        },
        System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
            CoInitializeEx, CoUninitialize,
        },
        System::Threading::CreateMutexW,
        UI::Shell::{
            FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING, FOFX_EARLYFAILURE,
            FOFX_RECYCLEONDELETE, FileOperation, IFileOperation, IShellItem,
            SHCreateItemFromParsingName,
        },
    },
    core::{HSTRING, w},
};

/// Pone `nuevo` en el lugar de `actual`, que conserva permisos, atributos y fecha de creación.
/// Devuelve `false` si `actual` no existe.
pub fn reemplazar(actual: &Path, nuevo: &Path) -> io::Result<bool> {
    let datos = match fs::metadata(actual) {
        Ok(datos) => datos,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if datos.permissions().readonly() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let cifrado = datos.file_attributes() & FILE_ATTRIBUTE_ENCRYPTED.0 != 0;
    let heredado = copiar_permisos(actual, nuevo).and_then(|()| copiar_atributos(&datos, nuevo));
    match heredado {
        // Nadie llega a ver que falta el archivo, y vale aunque otro programa lo esté leyendo.
        Ok(()) if !cifrado => fs::rename(nuevo, actual).map(|()| true),
        _ => reemplazar_con_windows(actual, nuevo),
    }
}

fn copiar_atributos(datos: &fs::Metadata, nuevo: &Path) -> io::Result<()> {
    let tiempos = fs::FileTimes::new().set_created(datos.created()?);
    fs::OpenOptions::new().write(true).open(nuevo)?.set_times(tiempos)?;
    let atributos = FILE_FLAGS_AND_ATTRIBUTES(datos.file_attributes());
    // SAFETY: la cadena termina en nulo y vive hasta después de la llamada.
    unsafe { SetFileAttributesW(&HSTRING::from(nuevo), atributos) }.map_err(|e| a_io(&e))
}

fn copiar_permisos(actual: &Path, nuevo: &Path) -> io::Result<()> {
    let (actual, nuevo) = (HSTRING::from(actual), HSTRING::from(nuevo));
    let (mut permisos, mut descriptor) = (ptr::null_mut(), PSECURITY_DESCRIPTOR::default());
    let mut copiar = || -> windows::core::Result<()> {
        let (mut control, mut revision) = (0, 0);
        // SAFETY: las cadenas terminan en nulo. `permisos` apunta dentro de `descriptor`, que se
        // libera después de usarlos.
        unsafe {
            GetNamedSecurityInfoW(
                &actual,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(&mut permisos),
                None,
                &mut descriptor,
            )
            .ok()?;
            GetSecurityDescriptorControl(descriptor, &mut control, &mut revision)?;
            let herencia = if control & SE_DACL_PROTECTED.0 != 0 {
                PROTECTED_DACL_SECURITY_INFORMATION
            } else {
                UNPROTECTED_DACL_SECURITY_INFORMATION
            };
            let partes = DACL_SECURITY_INFORMATION | herencia;
            SetNamedSecurityInfoW(&nuevo, SE_FILE_OBJECT, partes, None, None, Some(permisos), None)
                .ok()
        }
    };
    let resultado = copiar();
    if !descriptor.is_invalid() {
        // SAFETY: lo reservó `GetNamedSecurityInfoW` y ya no se usa.
        unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    }
    resultado.map_err(|e| a_io(&e))
}

/// Conserva también lo que el otro método no sabe copiar, pero deja un instante sin archivo.
fn reemplazar_con_windows(actual: &Path, nuevo: &Path) -> io::Result<bool> {
    let (actual, nuevo) = (HSTRING::from(actual), HSTRING::from(nuevo));
    // SAFETY: las cadenas terminan en nulo y viven hasta después de la llamada.
    let resultado =
        unsafe { ReplaceFileW(&actual, &nuevo, None, REPLACEFILE_IGNORE_MERGE_ERRORS, None, None) };
    match resultado {
        Ok(()) => Ok(true),
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(false),
        Err(e) => Err(a_io(&e)),
    }
}

/// `Ok(false)` si el usuario no quiso eliminar definitivamente algo que no cabe en la Papelera.
///
/// Solo Windows sabe si una unidad tiene Papelera. Si no la tiene, pregunta él mismo.
pub fn enviar_a_papelera(ruta: &Path) -> io::Result<bool> {
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: solo se crea tras un `CoInitializeEx` correcto en este mismo hilo.
            unsafe { CoUninitialize() };
        }
    }

    let eliminar = || -> windows::core::Result<bool> {
        // SAFETY: COM se inicia en este hilo antes de usarlo, y `Com` lo cierra al final,
        // después de soltar los objetos creados aquí.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
            let _com = Com;
            let operacion: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            operacion.SetOwnerWindow(HWND::default())?;
            operacion.SetOperationFlags(
                FOF_ALLOWUNDO
                    | FOF_NOCONFIRMATION
                    | FOF_WANTNUKEWARNING
                    | FOFX_RECYCLEONDELETE
                    | FOFX_EARLYFAILURE,
            )?;
            let elemento: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(ruta), None)?;
            operacion.DeleteItem(&elemento, None)?;
            match operacion.PerformOperations() {
                Err(e) if e.code() == E_ABORT => return Ok(false),
                otro => otro?,
            }
            Ok(!operacion.GetAnyOperationsAborted()?.as_bool())
        }
    };
    eliminar().map_err(|e| a_io(&e))
}

pub(crate) fn a_io(error: &windows::core::Error) -> io::Error {
    // Los errores de Win32 viajan dentro de un HRESULT con este prefijo.
    let codigo = error.code().0 as u32;
    if codigo >> 16 == 0x8007 {
        io::Error::from_raw_os_error((codigo & 0xFFFF) as i32)
    } else {
        io::Error::other(error.message())
    }
}

/// Hace saber al instalador que Codia está abierta, para que no la reemplace en uso.
/// El nombre es el mismo que en `instalador/codia.iss`. Windows la retira al cerrar Codia.
pub fn señalar_abierta() {
    // SAFETY: el nombre es una constante terminada en nulo. El objeto se conserva a propósito
    // hasta que termina el proceso.
    if let Err(error) = unsafe { CreateMutexW(None, false, w!("CodiaAbierta")) } {
        log::warn!(target: "codia", "El instalador no sabrá que Codia está abierta: {error}");
    }
}

/// Ajuste "Efectos de transparencia" de Windows.
pub fn transparencia_activada() -> bool {
    // Sin el dato se supone activada, como hace Windows.
    !windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|clave| clave.get_u32("EnableTransparency"))
        .is_ok_and(|valor| valor == 0)
}
