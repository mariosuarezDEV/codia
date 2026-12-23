//! Nombres de las variables de los archivos `.env`. Los valores se descartan al leerlos.

use std::{path::PathBuf, sync::Arc};

use codia_aplicacion::{ArchivosProyecto, Documentos, Lugar};
use codia_dominio::{
    ContenidoVariable, Posicion, Tramo, VariableEntorno, es_archivo_de_variables, variables_de,
};
use gpui_kit::*;

use super::arbol::nombre;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conocida {
    pub variable: VariableEntorno,
    pub ruta: PathBuf,
}

impl Conocida {
    pub fn archivo(&self) -> String {
        nombre(&self.ruta)
    }

    pub fn es_referencia(&self) -> bool {
        self.variable.contenido == ContenidoVariable::Referencia
    }

    pub fn lugar(&self) -> Lugar {
        let inicio = Posicion { linea: self.variable.linea, columna: 0 };
        Lugar { ruta: self.ruta.clone(), tramo: Tramo { inicio, fin: inicio } }
    }
}

pub struct Variables {
    archivos: Arc<dyn ArchivosProyecto>,
    documentos: Arc<Documentos>,
    raiz: PathBuf,
    lista: Vec<Conocida>,
    /// Sin ningún `.env` no hay con qué comparar: el proyecto las recibe de otra parte.
    pub hay_archivos: bool,
    _lectura: Task<()>,
}

impl Variables {
    pub fn nuevas(
        archivos: Arc<dyn ArchivosProyecto>,
        documentos: Arc<Documentos>,
        raiz: PathBuf,
    ) -> Self {
        Self {
            archivos,
            documentos,
            raiz,
            lista: vec![],
            hay_archivos: false,
            _lectura: Task::ready(()),
        }
    }

    pub fn afectan(&self, rutas: &[PathBuf]) -> bool {
        rutas.iter().any(|r| *r == self.raiz || es_archivo_de_variables(&nombre(r)))
    }

    pub fn leer(&mut self, cx: &mut Context<Self>) {
        let (archivos, documentos) = (self.archivos.clone(), self.documentos.clone());
        let raiz = self.raiz.clone();
        self._lectura = cx.spawn(async move |este, cx| {
            let leidas = smol::unblock(move || {
                let elementos = archivos.listar(&raiz).unwrap_or_default().into_iter();
                let suyos = elementos
                    .filter(|e| !e.es_carpeta && es_archivo_de_variables(&nombre(&e.ruta)));
                // `.env` va delante de `.env.local`: es el que manda si se repite un nombre.
                let documentos = suyos.filter_map(|e| documentos.abrir(&e.ruta).ok());
                let mut hay = false;
                let mut lista: Vec<Conocida> = vec![];
                for documento in documentos {
                    hay = true;
                    for variable in variables_de(&documento.guardado) {
                        if !lista.iter().any(|c| c.variable.nombre == variable.nombre) {
                            lista.push(Conocida { variable, ruta: documento.ruta.clone() });
                        }
                    }
                }
                (hay, lista)
            })
            .await;
            _ = este.update(cx, |este, cx| {
                if (este.hay_archivos, &este.lista) != (leidas.0, &leidas.1) {
                    (este.hay_archivos, este.lista) = leidas;
                    cx.notify();
                }
            });
        });
    }

    pub fn lista(&self) -> &[Conocida] {
        &self.lista
    }

    pub fn buscar(&self, nombre: &str) -> Option<&Conocida> {
        self.lista.iter().find(|c| c.variable.nombre == nombre)
    }

    /// Si el programa la encontraría: en un `.env` o en el propio Windows.
    pub fn existe(&self, nombre: &str) -> bool {
        self.buscar(nombre).is_some() || std::env::var_os(nombre).is_some()
    }
}
