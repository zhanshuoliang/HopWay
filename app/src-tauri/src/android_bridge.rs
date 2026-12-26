//! Android JNI bridge between HopWay's Rust runtime and Kotlin `com.kuaige.hopway.HopWayBridge`
//! / `HopWayVpnService`. On desktop platforms this module compiles to lightweight no-op stubs.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidAiAppStatus {
    pub package_name: String,
    pub label: String,
    pub installed: bool,
    pub enabled: bool,
}

pub const DEFAULT_ANDROID_AI_PACKAGES: &[&str] = &[
    "com.anthropic.claude",
    "com.openai.chatgpt",
    "com.google.android.apps.bard",
    "ai.perplexity.app.android",
    "ai.x.grok",
    "com.quora.poe",
    "com.microsoft.copilot",
];

pub fn default_label_for_package(pkg: &str) -> &str {
    match pkg {
        "com.anthropic.claude" => "Claude",
        "com.openai.chatgpt" => "ChatGPT",
        "com.google.android.apps.bard" => "Gemini",
        "ai.perplexity.app.android" => "Perplexity",
        "ai.x.grok" => "Grok",
        "com.quora.poe" => "Poe",
        "com.microsoft.copilot" => "Copilot",
        _ => pkg,
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use jni::{
        objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue},
        JNIEnv, JavaVM,
    };
    use std::sync::OnceLock;

    struct AndroidHandles {
        vm: JavaVM,
        bridge_cls: GlobalRef,
        app_ctx: GlobalRef,
    }

    static BRIDGE: OnceLock<AndroidHandles> = OnceLock::new();

    #[no_mangle]
    pub extern "system" fn Java_com_kuaige_hopway_HopWayBridge_nativeInitBridge(
        env: JNIEnv,
        _caller: JClass,
        bridge_cls: JClass,
        app_ctx: JObject,
    ) {
        if BRIDGE.get().is_some() {
            return;
        }
        let Ok(vm) = env.get_java_vm() else { return };
        let Ok(cls_ref) = env.new_global_ref(bridge_cls) else { return };
        let Ok(ctx_ref) = env.new_global_ref(app_ctx) else { return };
        let _ = BRIDGE.set(AndroidHandles {
            vm,
            bridge_cls: cls_ref,
            app_ctx: ctx_ref,
        });
    }

    fn with_bridge<T, F>(f: F) -> Result<T, String>
    where
        F: FnOnce(&mut JNIEnv, &JClass, &JObject) -> Result<T, String>,
    {
        if let Some(h) = BRIDGE.get() {
            let mut env = h
                .vm
                .attach_current_thread()
                .map_err(|e| format!("无法附加 Android JVM 线程：{e}"))?;
            let cls: &JClass = h.bridge_cls.as_obj().into();
            return f(&mut env, cls, h.app_ctx.as_obj());
        }

        // Fallback via ndk_context classloader so background Rust/Tokio threads never call raw
        // `env.find_class` against the bootstrap classloader before `nativeInitBridge`.
        let android_ctx = ndk_context::android_context();
        let vm_ptr = android_ctx.vm();
        let ctx_ptr = android_ctx.context();
        if vm_ptr.is_null() || ctx_ptr.is_null() {
            return Err("Android 运行时上下文尚未就绪".into());
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr.cast()) }
            .map_err(|e| format!("无法获取 JavaVM：{e}"))?;
        let mut env = vm
            .attach_current_thread()
            .map_err(|e| format!("无法附加 JVM 线程：{e}"))?;
        let ctx_obj = unsafe { JObject::from_raw(ctx_ptr.cast()) };
        let loader = env
            .call_method(&ctx_obj, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])
            .and_then(|v| v.l())
            .map_err(|e| format!("无法获取 ClassLoader：{e}"))?;
        let cls_name = env
            .new_string("com.kuaige.hopway.HopWayBridge")
            .map_err(|e| format!("构造类名失败：{e}"))?;
        let cls_obj = env
            .call_method(
                &loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&cls_name)],
            )
            .and_then(|v| v.l())
            .map_err(|e| format!("加载 HopWayBridge 类失败：{e}"))?;
        let cls_ref = env
            .new_global_ref(cls_obj)
            .map_err(|e| format!("保存 HopWayBridge 引用失败：{e}"))?;
        let ctx_ref = env
            .new_global_ref(&ctx_obj)
            .map_err(|e| format!("保存 Context 引用失败：{e}"))?;
        // Avoid dropping the borrowed raw ctx_obj reference owned by ndk_context.
        let _ = ctx_obj.into_raw();
        let cls: &JClass = cls_ref.as_obj().into();
        let res = f(&mut env, cls, ctx_ref.as_obj());
        drop(env);
        let _ = BRIDGE.set(AndroidHandles {
            vm,
            bridge_cls: cls_ref,
            app_ctx: ctx_ref,
        });
        res
    }

    pub fn native_library_dir() -> Option<PathBuf> {
        with_bridge(|env, cls, ctx| {
            let val = env
                .call_static_method(
                    cls,
                    "getNativeLibraryDir",
                    "(Landroid/content/Context;)Ljava/lang/String;",
                    &[JValue::Object(ctx)],
                )
                .map_err(|e| format!("读取 nativeLibraryDir 失败：{e}"))?
                .l()
                .map_err(|e| format!("返回值无效：{e}"))?;
            if val.is_null() {
                return Err("nativeLibraryDir 为空".into());
            }
            let s: String = env
                .get_string(&JString::from(val))
                .map_err(|e| format!("转换路径失败：{e}"))?
                .into();
            if s.trim().is_empty() {
                Err("nativeLibraryDir 为空".into())
            } else {
                Ok(PathBuf::from(s))
            }
        })
        .ok()
    }

    pub fn seed_bundled_assets(app_data_dir: &Path) {
        let dir_str = app_data_dir.to_string_lossy().into_owned();
        let _ = with_bridge(|env, cls, ctx| {
            let jdir = env
                .new_string(&dir_str)
                .map_err(|e| format!("字符串创建失败：{e}"))?;
            let _ = env
                .call_static_method(
                    cls,
                    "seedBundledAssets",
                    "(Landroid/content/Context;Ljava/lang/String;)Z",
                    &[JValue::Object(ctx), JValue::Object(&jdir)],
                )
                .map_err(|e| format!("释放内置资源失败：{e}"))?;
            Ok(())
        });
    }

    pub fn http_get(
        url: &str,
        proxy_port: Option<u16>,
        user_agent: Option<&str>,
        connect_ms: i32,
        read_ms: i32,
        max_bytes: usize,
    ) -> Result<(u16, String, Vec<u8>), String> {
        let max_i32 = i32::try_from(max_bytes).unwrap_or(i32::MAX);
        let ua = user_agent.unwrap_or("FlClash/0.8.80 clash-verge/v2.2.3 mihomo/1.19");
        let port_arg = proxy_port.map(i32::from).unwrap_or(0);

        let framed = with_bridge(|env, cls, ctx| {
            let jurl = env
                .new_string(url)
                .map_err(|e| format!("构造 URL 参数失败：{e}"))?;
            let jua = env
                .new_string(ua)
                .map_err(|e| format!("构造 UA 参数失败：{e}"))?;
            let val = env
                .call_static_method(
                    cls,
                    "httpGetFramed",
                    "(Landroid/content/Context;Ljava/lang/String;ILjava/lang/String;III)[B",
                    &[
                        JValue::Object(ctx),
                        JValue::Object(&jurl),
                        JValue::Int(port_arg),
                        JValue::Object(&jua),
                        JValue::Int(connect_ms),
                        JValue::Int(read_ms),
                        JValue::Int(max_i32),
                    ],
                )
                .map_err(|e| format!("调用 Android HTTP 失败：{e}"))?
                .l()
                .map_err(|e| format!("Android HTTP 返回值无效：{e}"))?;
            if val.is_null() {
                return Err("Android HTTP 返回空响应".into());
            }
            let arr = JByteArray::from(val);
            env.convert_byte_array(arr)
                .map_err(|e| format!("读取 HTTP 字节流失败：{e}"))
        })?;

        if framed.len() < 8 {
            return Err("Android HTTP 响应帧格式无效".into());
        }
        let status = i32::from_be_bytes([framed[0], framed[1], framed[2], framed[3]]);
        let hdr_len = i32::from_be_bytes([framed[4], framed[5], framed[6], framed[7]]);
        if status < 0 {
            let msg = String::from_utf8_lossy(&framed[8..]).trim().to_owned();
            return Err(if msg.is_empty() {
                format!("网络请求失败（错误码 {status}）")
            } else {
                msg
            });
        }
        let hdr_len = usize::try_from(hdr_len).unwrap_or(0);
        if 8 + hdr_len > framed.len() {
            return Err("Android HTTP 响应头长度越界".into());
        }
        let headers = String::from_utf8_lossy(&framed[8..8 + hdr_len]).into_owned();
        let body = framed[8 + hdr_len..].to_vec();
        Ok((status as u16, headers, body))
    }

    pub fn establish_vpn(
        mode: &str,
        allowed_pkgs: &[String],
        disallowed_pkgs: &[String],
    ) -> Result<i32, String> {
        let allowed_joined = allowed_pkgs.join("\n");
        let disallowed_joined = disallowed_pkgs.join("\n");
        let fd = with_bridge(|env, cls, ctx| {
            let jmode = env
                .new_string(mode)
                .map_err(|e| format!("构造模式参数失败：{e}"))?;
            let jallow = env
                .new_string(&allowed_joined)
                .map_err(|e| format!("构造允许列表失败：{e}"))?;
            let jdeny = env
                .new_string(&disallowed_joined)
                .map_err(|e| format!("构造绕过列表失败：{e}"))?;
            env.call_static_method(
                cls,
                "prepareAndEstablishVpn",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
                &[
                    JValue::Object(ctx),
                    JValue::Object(&jmode),
                    JValue::Object(&jallow),
                    JValue::Object(&jdeny),
                ],
            )
            .map_err(|e| format!("调用 VpnService 失败：{e}"))?
            .i()
            .map_err(|e| format!("VpnService 返回码无效：{e}"))
        })?;

        match fd {
            x if x > 0 => Ok(x),
            -1 => Err("未授予 Android VPN 权限，请在系统弹窗中点击允许".into()),
            -2 => Err("AI 专属护航模式下未检测到手机上已安装所选 AI 应用（如 Claude / ChatGPT），请先安装应用或切为「全局智能分流」".into()),
            _ => Err("建立 Android VpnService 虚拟网卡失败".into()),
        }
    }

    pub fn stop_vpn() {
        let _ = with_bridge(|env, cls, ctx| {
            let _ = env.call_static_method(
                cls,
                "stopVpn",
                "(Landroid/content/Context;)V",
                &[JValue::Object(ctx)],
            );
            Ok(())
        });
    }

    pub fn update_vpn_notification(title: &str, subtitle: &str, state: &str) {
        let _ = with_bridge(|env, cls, ctx| {
            let jtitle = env.new_string(title).map_err(|e| e.to_string())?;
            let jsub = env.new_string(subtitle).map_err(|e| e.to_string())?;
            let jstate = env.new_string(state).map_err(|e| e.to_string())?;
            let _ = env.call_static_method(
                cls,
                "updateNotification",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
                &[
                    JValue::Object(ctx),
                    JValue::Object(&jtitle),
                    JValue::Object(&jsub),
                    JValue::Object(&jstate),
                ],
            );
            Ok(())
        });
    }

    pub fn list_installed_ai_apps(enabled_pkgs: &[String]) -> Vec<AndroidAiAppStatus> {
        let mut candidates: Vec<String> = DEFAULT_ANDROID_AI_PACKAGES
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        for pkg in enabled_pkgs {
            let trimmed = pkg.trim();
            if !trimmed.is_empty() && !candidates.iter().any(|c| c == trimmed) {
                candidates.push(trimmed.to_owned());
            }
        }
        let joined = candidates.join("\n");
        let json_res = with_bridge(|env, cls, ctx| {
            let jpkgs = env.new_string(&joined).map_err(|e| e.to_string())?;
            let val = env
                .call_static_method(
                    cls,
                    "queryPackagesJson",
                    "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
                    &[JValue::Object(ctx), JValue::Object(&jpkgs)],
                )
                .map_err(|e| e.to_string())?
                .l()
                .map_err(|e| e.to_string())?;
            if val.is_null() {
                return Ok("[]".to_owned());
            }
            let s: String = env
                .get_string(&JString::from(val))
                .map_err(|e| e.to_string())?
                .into();
            Ok(s)
        });

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawPkg {
            package_name: String,
            label: String,
            installed: bool,
        }

        let parsed: Vec<RawPkg> = json_res
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        if parsed.is_empty() {
            return candidates
                .into_iter()
                .map(|pkg| AndroidAiAppStatus {
                    label: default_label_for_package(&pkg).to_owned(),
                    enabled: enabled_pkgs.iter().any(|e| e == &pkg),
                    installed: false,
                    package_name: pkg,
                })
                .collect();
        }

        parsed
            .into_iter()
            .map(|p| {
                let label = if p.label.trim().is_empty() {
                    default_label_for_package(&p.package_name).to_owned()
                } else {
                    p.label
                };
                let enabled = enabled_pkgs.iter().any(|e| e == &p.package_name);
                AndroidAiAppStatus {
                    package_name: p.package_name,
                    label,
                    installed: p.installed,
                    enabled,
                }
            })
            .collect()
    }

    pub fn launch_android_app(package_name: &str) -> Result<(), String> {
        let ok = with_bridge(|env, cls, ctx| {
            let jpkg = env
                .new_string(package_name)
                .map_err(|e| format!("构造包名失败：{e}"))?;
            env.call_static_method(
                cls,
                "launchApp",
                "(Landroid/content/Context;Ljava/lang/String;)Z",
                &[JValue::Object(ctx), JValue::Object(&jpkg)],
            )
            .map_err(|e| format!("启动应用失败：{e}"))?
            .z()
            .map_err(|e| format!("启动结果无效：{e}"))
        })?;
        if ok {
            Ok(())
        } else {
            Err(format!("未能打开应用「{package_name}」，请确认已安装"))
        }
    }

    pub fn download_file(url: &str, dest_path: &Path, proxy_port: Option<u16>) -> Result<(), String> {
        let dst_str = dest_path.to_string_lossy().into_owned();
        let port_arg = proxy_port.map(i32::from).unwrap_or(0);
        let err_msg = with_bridge(|env, cls, ctx| {
            let jurl = env.new_string(url).map_err(|e| format!("构造 URL 失败：{e}"))?;
            let jdst = env.new_string(&dst_str).map_err(|e| format!("构造路径失败：{e}"))?;
            let val = env
                .call_static_method(
                    cls,
                    "downloadFile",
                    "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;I)Ljava/lang/String;",
                    &[
                        JValue::Object(ctx),
                        JValue::Object(&jurl),
                        JValue::Object(&jdst),
                        JValue::Int(port_arg),
                    ],
                )
                .map_err(|e| format!("调用 Android 下载失败：{e}"))?
                .l()
                .map_err(|e| format!("Android 下载返回无效：{e}"))?;
            if val.is_null() {
                return Ok(String::new());
            }
            let s: String = env
                .get_string(&JString::from(val))
                .map_err(|e| format!("读取下载结果失败：{e}"))?
                .into();
            Ok(s)
        })?;
        if err_msg.trim().is_empty() {
            Ok(())
        } else {
            Err(err_msg)
        }
    }

    pub fn install_apk(apk_path: &Path) -> Result<(), String> {
        let path_str = apk_path.to_string_lossy().into_owned();
        let ok = with_bridge(|env, cls, ctx| {
            let jpath = env.new_string(&path_str).map_err(|e| format!("构造 APK 路径失败：{e}"))?;
            env.call_static_method(
                cls,
                "installApk",
                "(Landroid/content/Context;Ljava/lang/String;)Z",
                &[JValue::Object(ctx), JValue::Object(&jpath)],
            )
            .map_err(|e| format!("调用系统安装器失败：{e}"))?
            .z()
            .map_err(|e| format!("安装器返回无效：{e}"))
        })?;
        if ok {
            Ok(())
        } else {
            Err("未能调起 Android 安装器，请在系统设置中允许 HopWay「安装未知应用」".into())
        }
    }
}

#[cfg(target_os = "android")]
pub use imp::*;

#[cfg(not(target_os = "android"))]
#[allow(dead_code)]
pub fn native_library_dir() -> Option<PathBuf> {
    None
}

#[cfg(not(target_os = "android"))]
#[allow(dead_code)]
pub fn seed_bundled_assets(_app_data_dir: &Path) {}

#[cfg(not(target_os = "android"))]
#[allow(dead_code)]
pub fn establish_vpn(
    _mode: &str,
    _allowed_pkgs: &[String],
    _disallowed_pkgs: &[String],
) -> Result<i32, String> {
    Err("仅 Android 平台支持 VpnService".into())
}

#[cfg(not(target_os = "android"))]
#[allow(dead_code)]
pub fn stop_vpn() {}

#[cfg(not(target_os = "android"))]
#[allow(dead_code)]
pub fn update_vpn_notification(_title: &str, _subtitle: &str, _state: &str) {}

#[cfg(not(target_os = "android"))]
pub fn list_installed_ai_apps(_enabled_pkgs: &[String]) -> Vec<AndroidAiAppStatus> {
    Vec::new()
}

#[cfg(not(target_os = "android"))]
pub fn launch_android_app(_package_name: &str) -> Result<(), String> {
    Err("仅 Android 平台支持打开手机应用".into())
}

#[cfg(not(target_os = "android"))]
#[allow(dead_code)]
pub fn download_file(_url: &str, _dest_path: &Path, _proxy_port: Option<u16>) -> Result<(), String> {
    Err("仅 Android 平台支持此下载通道".into())
}

#[cfg(not(target_os = "android"))]
#[allow(dead_code)]
pub fn install_apk(_apk_path: &Path) -> Result<(), String> {
    Err("仅 Android 平台支持安装 APK".into())
}
