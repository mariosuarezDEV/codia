//! Escritura simulada y comprobaciones. Los resultados se guardan en JSON.
//!
//! "Tecla a pantalla" va desde que se entrega la tecla a GPUI hasta que termina de
//! enviarse el fotograma. No incluye el teclado, Windows ni el monitor.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, Entity, Keystroke, Window,
    component::input::{EditorState, Position},
    profiler::{self, FrameEvent, FrameTimingCollector},
};
use serde_json::{Value, json};

use crate::Ventana;

const TECLAS: usize = 300;

struct Prueba<'a> {
    ventana: AnyWindowHandle,
    vista: Entity<Ventana>,
    cx: &'a mut AsyncApp,
}

pub async fn ejecutar(
    ventana: AnyWindowHandle,
    vista: Entity<Ventana>,
    inicio: Instant,
    destino: &Path,
    parte: &str,
    cx: &mut AsyncApp,
) -> Result<()> {
    profiler::set_trace_enabled(true);
    let mut fotogramas = FrameTimingCollector::new();
    ventana.update(cx, |_, window, _| window.refresh())?;
    let mut prueba = Prueba { ventana, vista, cx };
    let primer_fotograma = prueba.siguiente_presentacion(&mut fotogramas, inicio).await;
    prueba.esperar(2000).await;

    let mut resultado = json!({"primer_fotograma_ms": primer_fotograma.map(ms)});
    let lineas = prueba.editor(|e, _, _| e.text().to_string().lines().count())?;
    resultado["lineas"] = json!(lineas);
    if parte == "edicion" {
        let mitad = lineas as u32 / 2;
        resultado["escribir_comentario"] = prueba
            .escribir(mitad, "# hola mundo ", &mut fotogramas)
            .await?;
        resultado["escribir_codigo"] = prueba
            .escribir(mitad + 200, "x = abc(1) + y ", &mut fotogramas)
            .await?;
        resultado["desplazar"] = prueba.desplazar(&mut fotogramas).await?;
        resultado["cursores"] = prueba.varios_cursores().await?;
        resultado["plegado"] = prueba.plegado()?;
    } else {
        resultado["autocompletado"] = prueba.autocompletado().await?;
    }

    std::fs::write(destino, serde_json::to_string_pretty(&resultado)?)?;
    Ok(())
}

impl Prueba<'_> {
    async fn esperar(&self, milisegundos: u64) {
        self.cx
            .background_executor()
            .timer(Duration::from_millis(milisegundos))
            .await;
    }

    fn editor<R>(
        &mut self,
        accion: impl FnOnce(&mut EditorState, &mut Window, &mut gpui_kit::Context<EditorState>) -> R,
    ) -> Result<R> {
        let editor = self
            .cx
            .update(|cx: &mut App| self.vista.read(cx).editor.clone());
        self.ventana.update(self.cx, |_, window, cx| {
            editor.update(cx, |e, cx| accion(e, window, cx))
        })
    }

    fn tecla(&mut self, tecla: &'static str) -> Result<()> {
        let tecla = Keystroke::parse(tecla)?;
        self.ventana.update(self.cx, |_, window, cx| {
            window.dispatch_keystroke(tecla, cx)
        })?;
        Ok(())
    }

    fn letra(&mut self, letra: char) -> Result<()> {
        let tecla = Keystroke {
            key: if letra == ' ' {
                "space".into()
            } else {
                letra.to_string()
            },
            key_char: Some(letra.to_string()),
            ..Default::default()
        };
        self.ventana.update(self.cx, |_, window, cx| {
            window.dispatch_keystroke(tecla, cx)
        })?;
        Ok(())
    }

    fn ir_a(&mut self, linea: u32) -> Result<()> {
        self.editor(|e, window, cx| e.set_cursor_position(Position::new(linea, 0), window, cx))
    }

    async fn siguiente_presentacion(
        &self,
        fotogramas: &mut FrameTimingCollector,
        desde: Instant,
    ) -> Option<Duration> {
        // El temporizador de Windows tarda hasta 15 ms: se limita por reloj, no por vueltas.
        while desde.elapsed() < Duration::from_millis(600) {
            for evento in fotogramas.collect_unseen() {
                if let FrameEvent::Present(envio) = evento
                    && envio.present_start >= desde
                {
                    return Some(envio.present_end - desde);
                }
            }
            self.esperar(1).await;
        }
        None
    }

    async fn escribir(
        &mut self,
        linea: u32,
        patron: &str,
        fotogramas: &mut FrameTimingCollector,
    ) -> Result<Value> {
        self.ir_a(linea)?;
        self.esperar(300).await;
        let (mut total, mut proceso, mut perdidas) = (vec![], vec![], 0);
        for (indice, letra) in patron.chars().cycle().take(TECLAS).enumerate() {
            if indice % 60 == 59 {
                self.tecla("enter")?;
                self.esperar(40).await;
            }
            fotogramas.collect_unseen();
            let antes = Instant::now();
            self.letra(letra)?;
            proceso.push(ms(antes.elapsed()));
            match self.siguiente_presentacion(fotogramas, antes).await {
                Some(tiempo) => total.push(ms(tiempo)),
                None => perdidas += 1,
            }
            // Pausa variable para no quedar sincronizado con el refresco del monitor.
            self.esperar(17 + (indice as u64 * 7) % 16).await;
        }
        self.tecla("escape")?;
        Ok(json!({
            "tecla_a_pantalla_ms": resumen(total),
            "proceso_de_la_tecla_ms": resumen(proceso),
            "sin_fotograma": perdidas
        }))
    }

    async fn desplazar(&mut self, fotogramas: &mut FrameTimingCollector) -> Result<Value> {
        fotogramas.collect_unseen();
        let desde = Instant::now();
        while desde.elapsed() < Duration::from_secs(5) {
            self.tecla("pagedown")?;
            self.esperar(8).await;
        }
        let (mut dibujo, mut envios) = (vec![], vec![]);
        for evento in fotogramas.collect_unseen() {
            match evento {
                FrameEvent::Draw(dibujado) => dibujo.push(ms(dibujado.draw_duration())),
                FrameEvent::Present(envio) => envios.push(envio.present_end),
            }
        }
        let intervalos = envios.windows(2).map(|par| ms(par[1] - par[0])).collect();
        Ok(json!({
            "fotogramas_por_segundo": envios.len() as f64 / desde.elapsed().as_secs_f64(),
            "dibujo_ms": resumen(dibujo),
            "intervalo_ms": resumen(intervalos)
        }))
    }

    async fn varios_cursores(&mut self) -> Result<Value> {
        self.editor(|e, window, cx| {
            e.set_cursor_position(Position::new(0, 0), window, cx);
            e.insert("a\nb\nc\n", window, cx);
            e.set_cursor_position(Position::new(0, 0), window, cx);
        })?;
        self.esperar(100).await;
        self.tecla("ctrl-alt-down")?;
        self.tecla("ctrl-alt-down")?;
        let cursores = self.editor(|e, _, _| e.selections().len())?;
        self.letra('z')?;
        let texto = self.editor(|e, _, _| e.text().slice(0..9).to_string())?;
        self.tecla("escape")?;
        Ok(json!({"cursores": cursores, "texto": texto, "correcto": texto == "za\nzb\nzc\n"}))
    }

    fn plegado(&mut self) -> Result<Value> {
        self.editor(|e, _, cx| {
            let bloques = e.fold_candidates().len();
            let antes = Instant::now();
            e.fold_all(cx);
            let plegar = ms(antes.elapsed());
            let plegados = e.display_map().folded_ranges().len();
            e.unfold_all(cx);
            json!({"bloques": bloques, "plegados": plegados, "plegar_todo_ms": plegar})
        })
    }

    async fn autocompletado(&mut self) -> Result<Value> {
        let Some(python) = self.cx.update(|cx| self.vista.read(cx).python.clone()) else {
            return Ok(Value::Null);
        };
        // Tras la escritura simulada, basedpyright puede seguir analizando.
        self.editor(|e, window, cx| {
            let fin = e.text().len();
            let posicion = gpui_kit::component::input::RopeExt::offset_to_position(e.text(), fin);
            e.set_cursor_position(posicion, window, cx);
            e.insert("\nimport json\n", window, cx);
        })?;
        let antes = Instant::now();
        let (texto, byte) = self.editor(|e, _, _| (e.text().clone(), e.cursor()))?;
        python
            .cliente
            .pedir("textDocument/hover", python.posicion(&texto, byte))
            .await?;
        let puesta_al_dia = ms(antes.elapsed());

        let mut miembros = vec![];
        let mut con_dumps = 0;
        for _ in 0..10 {
            for letra in "json".chars() {
                self.letra(letra)?;
                self.esperar(30).await;
            }
            self.tecla("escape")?;
            let antes = Instant::now();
            self.letra('.')?;
            let menu = self.esperar_menu().await?;
            miembros.push(ms(antes.elapsed()));
            con_dumps += usize::from(menu.iter().any(|m| m == "dumps"));
            self.tecla("escape")?;
            self.tecla("enter")?;
            self.esperar(100).await;
        }

        // Importación automática: aceptar `OrderedDict` debe agregar su `from ... import`.
        for letra in "OrderedDic".chars() {
            self.letra(letra)?;
            self.esperar(60).await;
        }
        self.esperar(1500).await;
        let opciones = self.esperar_menu().await?;
        self.tecla("enter")?;
        self.esperar(200).await;
        let importado = self.editor(|e, _, _| {
            let texto = e.text().to_string();
            texto
                .lines()
                .filter(|l| l.contains("OrderedDict"))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })?;
        let correcto = importado
            .iter()
            .any(|l| l.starts_with("from ") && l.contains("import"))
            && importado.last().is_some_and(|l| l == "OrderedDict");
        self.esperar(2500).await;
        // Deja el menú abierto para la captura.
        self.tecla("enter")?;
        for letra in "json.d".chars() {
            self.letra(letra)?;
            self.esperar(60).await;
        }
        self.esperar_menu().await?;
        let problemas = self.cx.update(|cx| self.vista.read(cx).problemas);
        Ok(json!({
            "puesta_al_dia_ms": puesta_al_dia,
            "punto_a_menu_ms": resumen(miembros),
            "json_ofrece_dumps_de_10": con_dumps,
            "opciones_orderedDict": opciones.iter().take(5).collect::<Vec<_>>(),
            "importacion_automatica": correcto,
            "lineas_con_orderedDict": importado,
            "problemas_mostrados": problemas,
            "pid_servidor": python.cliente.id_proceso()
        }))
    }

    async fn esperar_menu(&mut self) -> Result<Vec<String>> {
        let limite = Instant::now() + Duration::from_secs(20);
        while Instant::now() < limite {
            let menu = self.editor(|e, _, _| {
                let menu = e.completion_menu_state();
                menu.open.then(|| {
                    menu.items
                        .iter()
                        .map(|i| i.label.clone())
                        .collect::<Vec<_>>()
                })
            })?;
            if let Some(menu) = menu {
                return Ok(menu);
            }
            self.esperar(2).await;
        }
        None.context("el menú de autocompletado no se abrió en 20 s")
    }
}

fn ms(duracion: Duration) -> f64 {
    (duracion.as_secs_f64() * 100_000.).round() / 100.
}

fn resumen(mut valores: Vec<f64>) -> Value {
    if valores.is_empty() {
        return Value::Null;
    }
    valores.sort_by(f64::total_cmp);
    let percentil = |p: f64| valores[((valores.len() - 1) as f64 * p).round() as usize];
    json!({
        "muestras": valores.len(),
        "p50": percentil(0.50),
        "p95": percentil(0.95),
        "p99": percentil(0.99),
        "maximo": percentil(1.0)
    })
}
