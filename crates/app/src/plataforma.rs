//! What the system does for us: playing videos and opening other screens.

/// Queue for the player. The account never reaches it: only public ids.
pub struct Cola {
    pub ids: Vec<String>,
    pub indice: usize,
}

pub trait Plataforma: Send + Sync {
    fn reproducir(&self, cola: &Cola) -> Result<(), String>;
    fn abrir_navegador(&self, url: &str) -> Result<(), String>;
    /// Android's screen to choose which links this app opens.
    fn ajustar_enlaces(&self) -> Result<(), String>;
    /// Asks for the addresses of a video. They come back through [`crate::tele::entregar`].
    /// It also keeps the phone awake until [`Plataforma::soltar_tele`].
    fn preparar_para_tele(&self, id: &str) -> Result<(), String>;
    fn compartir(&self, texto: &str) -> Result<(), String>;
    /// The TV no longer needs the phone.
    fn soltar_tele(&self);
}

/// Desktop stand-in, used only to preview the interface.
pub struct Escritorio;

impl Plataforma for Escritorio {
    fn reproducir(&self, cola: &Cola) -> Result<(), String> {
        println!("reproducir {}", cola.ids[cola.indice]);
        Ok(())
    }
    fn abrir_navegador(&self, url: &str) -> Result<(), String> {
        println!("abrir {url}");
        Ok(())
    }
    fn ajustar_enlaces(&self) -> Result<(), String> {
        println!("ajustar enlaces");
        Ok(())
    }
    fn compartir(&self, texto: &str) -> Result<(), String> {
        println!("compartir {texto}");
        Ok(())
    }
    fn preparar_para_tele(&self, id: &str) -> Result<(), String> {
        println!("preparar {id}");
        Ok(())
    }
    fn soltar_tele(&self) {
        println!("soltar");
    }
}

/// Starts activities through JNI. It builds on every target so that `cargo check` covers it.
pub mod android {
    use super::{Cola, Plataforma};
    use jni::objects::{GlobalRef, JObject, JValue};
    use jni::{JNIEnv, JavaVM};

    pub struct Android {
        vm: JavaVM,
        actividad: GlobalRef,
    }

    impl Android {
        /// # Safety
        /// Both pointers must be the valid ones handed over by the running activity.
        pub unsafe fn nuevo(vm: *mut std::ffi::c_void, actividad: *mut std::ffi::c_void) -> Result<Self, String> {
            let vm = unsafe { JavaVM::from_raw(vm.cast()) }.map_err(|e| e.to_string())?;
            let actividad = {
                let env = vm.attach_current_thread_permanently().map_err(|e| e.to_string())?;
                let objeto = unsafe { JObject::from_raw(actividad.cast()) };
                env.new_global_ref(&objeto).map_err(|e| e.to_string())?
            };
            Ok(Self { vm, actividad })
        }

        fn con_entorno(
            &self,
            f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<()>,
        ) -> Result<(), String> {
            let mut env = self.vm.attach_current_thread().map_err(|e| e.to_string())?;
            let r = f(&mut env, self.actividad.as_obj());
            // A pending Java exception would abort the process on the next JNI call.
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_describe();
                let _ = env.exception_clear();
            }
            r.map_err(|e| e.to_string())
        }
    }

    fn lanzar(env: &mut JNIEnv, actividad: &JObject, intent: &JObject) -> jni::errors::Result<()> {
        env.call_method(actividad, "startActivity", "(Landroid/content/Intent;)V", &[intent.into()])?;
        Ok(())
    }

    impl Plataforma for Android {
        fn reproducir(&self, cola: &Cola) -> Result<(), String> {
            self.con_entorno(|env, actividad| {
                let intent = env.new_object("android/content/Intent", "()V", &[])?;
                let clase = env.new_string("app.butaca.ReproductorActivity")?;
                env.call_method(
                    &intent,
                    "setClassName",
                    "(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;",
                    &[actividad.into(), (&clase).into()],
                )?;
                let ids = env.new_object_array(cola.ids.len() as i32, "java/lang/String", JObject::null())?;
                for (i, id) in cola.ids.iter().enumerate() {
                    let id = env.new_string(id)?;
                    env.set_object_array_element(&ids, i as i32, &id)?;
                    env.delete_local_ref(id)?;
                }
                let clave = env.new_string("ids")?;
                env.call_method(
                    &intent,
                    "putExtra",
                    "(Ljava/lang/String;[Ljava/lang/String;)Landroid/content/Intent;",
                    &[(&clave).into(), (&ids).into()],
                )?;
                let clave = env.new_string("indice")?;
                env.call_method(
                    &intent,
                    "putExtra",
                    "(Ljava/lang/String;I)Landroid/content/Intent;",
                    &[(&clave).into(), JValue::Int(cola.indice as i32)],
                )?;
                // FLAG_ACTIVITY_NEW_TASK: the player lives in its own task, so that it can float.
                env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(0x1000_0000)])?;
                lanzar(env, actividad, &intent)
            })
        }

        fn abrir_navegador(&self, url: &str) -> Result<(), String> {
            self.lanzar_accion("android.intent.action.VIEW", Some(url))
        }

        fn ajustar_enlaces(&self) -> Result<(), String> {
            let propia = Some("package:app.butaca");
            // The first one exists since Android 12.
            self.lanzar_accion("android.settings.APP_OPEN_BY_DEFAULT_SETTINGS", propia)
                .or_else(|_| self.lanzar_accion("android.settings.APPLICATION_DETAILS_SETTINGS", propia))
        }

        fn compartir(&self, texto: &str) -> Result<(), String> {
            self.con_entorno(|env, actividad| {
                let accion = env.new_string("android.intent.action.SEND")?;
                let intent =
                    env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[(&accion).into()])?;
                let tipo = env.new_string("text/plain")?;
                let de_texto = "(Ljava/lang/String;)Landroid/content/Intent;";
                env.call_method(&intent, "setType", de_texto, &[(&tipo).into()])?;
                let (clave, texto) = (env.new_string("android.intent.extra.TEXT")?, env.new_string(texto)?);
                env.call_method(
                    &intent,
                    "putExtra",
                    "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                    &[(&clave).into(), (&texto).into()],
                )?;
                let selector = env
                    .call_static_method(
                        "android/content/Intent",
                        "createChooser",
                        "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                        &[(&intent).into(), (&JObject::null()).into()],
                    )?
                    .l()?;
                lanzar(env, actividad, &selector)
            })
        }

        fn preparar_para_tele(&self, id: &str) -> Result<(), String> {
            self.servicio("startForegroundService", "(Landroid/content/Intent;)Landroid/content/ComponentName;", Some(id))
        }

        fn soltar_tele(&self) {
            let _ = self.servicio("stopService", "(Landroid/content/Intent;)Z", None);
        }
    }

    impl Android {
        fn servicio(&self, accion: &str, firma: &str, id: Option<&str>) -> Result<(), String> {
            self.con_entorno(|env, actividad| {
                let intent = env.new_object("android/content/Intent", "()V", &[])?;
                let clase = env.new_string("app.butaca.TeleService")?;
                env.call_method(
                    &intent,
                    "setClassName",
                    "(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;",
                    &[actividad.into(), (&clase).into()],
                )?;
                if let Some(id) = id {
                    let (clave, id) = (env.new_string("id")?, env.new_string(id)?);
                    env.call_method(
                        &intent,
                        "putExtra",
                        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                        &[(&clave).into(), (&id).into()],
                    )?;
                }
                env.call_method(actividad, accion, firma, &[(&intent).into()])?;
                Ok(())
            })
        }

        fn lanzar_accion(&self, accion: &str, uri: Option<&str>) -> Result<(), String> {
            self.con_entorno(|env, actividad| {
                let accion = env.new_string(accion)?;
                let intent =
                    env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[(&accion).into()])?;
                if let Some(uri) = uri {
                    let uri = env.new_string(uri)?;
                    let uri = env
                        .call_static_method(
                            "android/net/Uri",
                            "parse",
                            "(Ljava/lang/String;)Landroid/net/Uri;",
                            &[(&uri).into()],
                        )?
                        .l()?;
                    env.call_method(
                        &intent,
                        "setData",
                        "(Landroid/net/Uri;)Landroid/content/Intent;",
                        &[(&uri).into()],
                    )?;
                }
                lanzar(env, actividad, &intent)
            })
        }
    }

    /// `TeleService.entregar`: the addresses of a video, or why there are none, as JSON.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_app_butaca_TeleService_entregar(
        mut env: JNIEnv,
        _: jni::objects::JClass,
        id: jni::objects::JString,
        json: jni::objects::JString,
    ) {
        let (Ok(id), Ok(json)) = (env.get_string(&id).map(String::from), env.get_string(&json).map(String::from))
        else {
            return;
        };
        crate::tele::entregar(&id, &json);
    }

    /// `Puente.llamar`: what the player asks of the account. It waits for the network.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_app_butaca_Puente_llamar<'a>(
        mut env: JNIEnv<'a>,
        _: jni::objects::JClass,
        directorio: jni::objects::JString,
        accion: jni::objects::JString,
        datos: jni::objects::JString,
    ) -> jni::objects::JString<'a> {
        let mut leer = |t| env.get_string(&t).map(String::from).unwrap_or_default();
        let (directorio, accion, datos) = (leer(directorio), leer(accion), leer(datos));
        // Unwinding into Java would end the app.
        let r = std::panic::catch_unwind(|| {
            let cliente = crate::puente::cliente(std::path::Path::new(&directorio));
            crate::puente::llamar(&cliente, &accion, &datos)
        });
        env.new_string(r.unwrap_or_else(|_| r#"{"error":"Fallo interno."}"#.into())).unwrap_or_default()
    }
}
