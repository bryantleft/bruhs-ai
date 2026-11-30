//! User-controlled permissions and local verification, shared with task agents.
use crate::ui::{Button, ButtonSize, ButtonVariant, Input};
use bruhs_models::local_tools::*;
use leptos::prelude::*;
use serde::{de::DeserializeOwned, Serialize};

pub async fn request<T: DeserializeOwned, B: Serialize + ?Sized>(
    method: &str,
    path: &str,
    body: Option<&B>,
) -> Result<T, String> {
    let url = format!("{}{path}", crate::api::BASE_URL);
    let request = match method {
        "GET" => gloo_net::http::Request::get(&url),
        "POST" => gloo_net::http::Request::post(&url),
        "DELETE" => gloo_net::http::Request::delete(&url),
        _ => return Err("Unsupported local-tool request method".into()),
    };
    let response = match body {
        Some(body) => {
            request
                .json(body)
                .map_err(|error| error.to_string())?
                .send()
                .await
        }
        None => request.send().await,
    }
    .map_err(|error| error.to_string())?;
    if !response.ok() {
        return Err(response
            .text()
            .await
            .unwrap_or_else(|_| format!("Local tools request failed ({})", response.status())));
    }
    response.json().await.map_err(|error| error.to_string())
}

#[component]
pub fn LocalToolsPanel() -> impl IntoView {
    let button = |label: &'static str, busy: RwSignal<bool>, action: Callback<()>| {
        view! { <Button variant=ButtonVariant::Outline size=ButtonSize::Small disabled=Signal::derive(move || busy.get()) on_click=Callback::new(move |_| action.run(()))>{label}</Button> }
    };
    let snapshot = RwSignal::new(LocalToolsSnapshot::default());
    let principal = RwSignal::new("Workbench".to_string());
    let url = RwSignal::new("http://localhost:3000".to_string());
    let selector = RwSignal::new(String::new());
    let text = RwSignal::new(String::new());
    let x = RwSignal::new("0".to_string());
    let y = RwSignal::new("0".to_string());
    let devices = RwSignal::new(DeviceInventory::default());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let result = RwSignal::new(None::<ToolReply>);
    let refresh = Callback::new(move |_: ()| {
        wasm_bindgen_futures::spawn_local(async move {
            match request::<LocalToolsSnapshot, ()>("GET", "/api/local-tools", None).await {
                Ok(value) => {
                    let _ = snapshot.try_set(value);
                }
                Err(message) => {
                    let _ = error.try_set(Some(message));
                }
            }
        });
    });
    refresh.run(());
    let enable = Callback::new(move |scope: ToolScope| {
        busy.set(true);
        error.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            let operation = async {
                let grant: ToolGrant = request(
                    "POST",
                    "/api/local-tools/grants",
                    Some(&GrantRequest {
                        principal: principal.get_untracked(),
                        scope,
                    }),
                )
                .await?;
                match scope {
                    ToolScope::Browser => {
                        let _: BrowserSession = request(
                            "POST",
                            "/api/local-tools/browser/start",
                            Some(&BrowserStart {
                                grant_id: grant.id,
                                url: url.get_untracked(),
                            }),
                        )
                        .await?;
                    }
                    ToolScope::Devices => {
                        let inventory: DeviceInventory = request::<_, ()>(
                            "GET",
                            &format!("/api/local-tools/devices?grant_id={}", grant.id),
                            None,
                        )
                        .await?;
                        let _ = devices.try_set(inventory);
                    }
                    ToolScope::Dictation => {}
                }
                Ok::<_, String>(())
            }
            .await;
            if let Err(message) = operation {
                let _ = error.try_set(Some(message));
            }
            let _ = busy.try_set(false);
            refresh.run(());
        });
    });
    let browser_action =
        Callback::new(move |(session, action): (BrowserSession, BrowserAction)| {
            busy.set(true);
            error.set(None);
            wasm_bindgen_futures::spawn_local(async move {
                match request(
                    "POST",
                    "/api/local-tools/browser/command",
                    Some(&BrowserCommand {
                        grant_id: session.grant_id,
                        session_id: session.id,
                        command: action,
                    }),
                )
                .await
                {
                    Ok(reply) => {
                        let _ = result.try_set(Some(reply));
                    }
                    Err(message) => {
                        let _ = error.try_set(Some(message));
                    }
                }
                let _ = busy.try_set(false);
                refresh.run(());
            });
        });
    let device_action = Callback::new(move |(device, command): (Device, DeviceAction)| {
        let grant = snapshot.with_untracked(|snapshot| {
            snapshot
                .grants
                .iter()
                .find(|grant| {
                    grant.scope == ToolScope::Devices
                        && grant.principal == principal.get_untracked()
                })
                .cloned()
        });
        let Some(grant) = grant else {
            error.set(Some("Allow devices for this task first.".into()));
            return;
        };
        busy.set(true);
        error.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            match request(
                "POST",
                "/api/local-tools/devices/command",
                Some(&DeviceCommand {
                    grant_id: grant.id,
                    device_id: device.id,
                    platform: device.platform,
                    command,
                }),
            )
            .await
            {
                Ok(reply) => {
                    let _ = result.try_set(Some(reply));
                }
                Err(message) => {
                    let _ = error.try_set(Some(message));
                }
            }
            let _ = busy.try_set(false);
        });
    });
    view! { <section class="min-w-0 space-y-4" aria-label="Local verification tools">
        <div class="space-y-1"><h2 class="text-body font-medium text-rambutan-100">"Local verification"</h2><p class="text-label-sm text-rambutan-400">"Allow a named task to use a separate browser or your connected devices. Revoking access closes its browser and blocks new actions."</p></div>
        <label class="block space-y-1 text-label-sm text-rambutan-300"><span>"Task or user"</span><Input aria_label="Task or user for local tool access" value=Signal::derive(move || principal.get()) on_input=Callback::new(move |value| principal.set(value)) /></label>
        <label class="block space-y-1 text-label-sm text-rambutan-300"><span>"Page URL"</span><Input aria_label="Local browser URL" value=Signal::derive(move || url.get()) on_input=Callback::new(move |value| url.set(value)) /></label>
        <div class="flex flex-wrap gap-2">
            {button("Allow browser and open", busy, Callback::new(move |_| enable.run(ToolScope::Browser)))}
            {button("Allow devices and refresh", busy, Callback::new(move |_| enable.run(ToolScope::Devices)))}
            {button("Refresh permissions", busy, refresh)}
        </div>
        <div class="space-y-2">{move || snapshot.get().grants.into_iter().map(|grant| {
            let id=grant.id.clone();
            view! { <div class="flex flex-wrap items-center justify-between gap-2 rounded-grape bg-longan-950 p-2 text-label-sm text-rambutan-200"><span>{format!("{}: {:?}", grant.principal, grant.scope)}</span>
                <Button variant=ButtonVariant::Destructive size=ButtonSize::Small on_click=Callback::new(move |_| {
                    let id=id.clone(); wasm_bindgen_futures::spawn_local(async move { match request::<serde_json::Value, ()>("DELETE", &format!("/api/local-tools/grants/{id}"), None).await { Ok(_) => refresh.run(()), Err(message) => { let _=error.try_set(Some(message)); } } });
                })>"Revoke"</Button></div> }
        }).collect_view()}</div>
        <div class="space-y-3">{move || snapshot.get().browsers.into_iter().map(|session| {
            let actions=[("Inspect page", BrowserAction::Snapshot), ("Screenshot", BrowserAction::Screenshot), ("Console", BrowserAction::Console), ("Network", BrowserAction::Network)];
            let navigate=session.clone(); let click=session.clone(); let fill=session.clone();
            view! { <div class="min-w-0 space-y-2 rounded-grape bg-longan-950 p-3"><p class="break-all text-label-sm text-rambutan-300">{session.url.clone()}</p><div class="flex flex-wrap gap-2">
                {actions.into_iter().map(|(label, action)| { let session=session.clone(); button(label,busy,Callback::new(move |_| browser_action.run((session.clone(),action.clone())))) }).collect_view()}
                {button("Navigate to URL",busy,Callback::new(move |_| browser_action.run((navigate.clone(),BrowserAction::Navigate{url:url.get_untracked()}))))}
            </div>
            <Input aria_label="Browser CSS selector" placeholder="CSS selector" value=Signal::derive(move || selector.get()) on_input=Callback::new(move |value| selector.set(value)) />
            <Input aria_label="Text to fill in browser" placeholder="Text to fill" value=Signal::derive(move || text.get()) on_input=Callback::new(move |value| text.set(value)) />
            <div class="flex flex-wrap gap-2">{button("Click element",busy,Callback::new(move |_| browser_action.run((click.clone(),BrowserAction::Click{selector:selector.get_untracked()}))))}{button("Fill element",busy,Callback::new(move |_| browser_action.run((fill.clone(),BrowserAction::Fill{selector:selector.get_untracked(),text:Some(text.get_untracked()),secret:None,submit:false}))))}</div>
            </div> }
        }).collect_view()}</div>
        <div class="space-y-2">{move || devices.get().diagnostics.into_iter().map(|message| view! { <p class="text-label-sm text-rambutan-400">{message}</p> }).collect_view()}</div>
        <div class="flex flex-wrap gap-2"><Input aria_label="Device tap X" placeholder="X" value=Signal::derive(move || x.get()) on_input=Callback::new(move |value| x.set(value)) /><Input aria_label="Device tap Y" placeholder="Y" value=Signal::derive(move || y.get()) on_input=Callback::new(move |value| y.set(value)) /></div>
        <div class="space-y-3">{move || devices.get().devices.into_iter().map(|device| {
            let tap=device.clone(); let typed=device.clone(); let opened=device.clone();
            view! { <div class="min-w-0 space-y-2 rounded-grape bg-longan-950 p-3"><p class="text-label-sm text-rambutan-200">{format!("{}: {}",device.name,device.state)}</p><div class="flex flex-wrap gap-2">
                {[ ("Screenshot",DeviceAction::Screenshot),("Start simulator",DeviceAction::Boot),("Stop simulator",DeviceAction::Shutdown),("Home",DeviceAction::Home),("Back",DeviceAction::Back) ].into_iter().map(|(label,action)|{let device=device.clone();button(label,busy,Callback::new(move |_|device_action.run((device.clone(),action.clone()))))}).collect_view()}
                {button("Tap coordinates",busy,Callback::new(move |_| match(x.get_untracked().parse(),y.get_untracked().parse()){(Ok(x),Ok(y))=>device_action.run((tap.clone(),DeviceAction::Tap{x,y})),_=>error.set(Some("Enter nonnegative X and Y coordinates.".into()))}))}
                {button("Type text",busy,Callback::new(move |_|device_action.run((typed.clone(),DeviceAction::Type{text:text.get_untracked()}))))}
                {button("Open URL",busy,Callback::new(move |_|device_action.run((opened.clone(),DeviceAction::OpenUrl{url:url.get_untracked()}))))}
            </div></div> }
        }).collect_view()}</div>
        <Show when=move || busy.get()><p class="text-label-sm text-rambutan-400" role="status">"Running local tool"</p></Show>
        {move || error.get().map(|message|view!{<p class="break-words text-label-sm text-lychee-300" role="alert">{message}</p>})}
        {move || result.get().map(|reply| view!{<div class="min-w-0 space-y-2">{reply.image.map(|image|view!{<img class="max-h-[32rem] max-w-full rounded-grape object-contain" src=format!("data:{};base64,{}",image.mime_type,image.base64) alt="Local verification screenshot" />})}<pre class="max-h-80 overflow-auto whitespace-pre-wrap break-words rounded-grape bg-longan-950 p-3 text-label-sm text-rambutan-200">{serde_json::to_string_pretty(&reply.value).unwrap_or_default()}</pre></div>})}
    </section> }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DictationPhase {
    Idle,
    Starting,
    Recording,
    Transcribing,
}

struct ComposerRecording {
    recorder: super::voice_enroll::Recorder,
    grant: String,
    project: Option<String>,
}

#[component]
pub fn DictationButton(on_text: Callback<String>) -> impl IntoView {
    let thread = expect_context::<crate::state::ActiveThreadId>().0;
    let owner = StoredValue::new(thread.get_untracked());
    let active_project = expect_context::<crate::state::ActiveProjectSignal>().0;
    let recording = StoredValue::new_local(None::<ComposerRecording>);
    let phase = RwSignal::new(DictationPhase::Idle);
    let error = RwSignal::new(None::<String>);
    let generation = RwSignal::new(0_u64);
    let mic = NodeRef::<leptos::html::Button>::new();
    let dismiss_button = NodeRef::<leptos::html::Button>::new();
    on_cleanup(move || {
        generation.update(|value| *value = value.wrapping_add(1));
        recording.update_value(|value| {
            value.take();
        });
    });

    let is_current = move |expected| {
        generation.try_get_untracked() == Some(expected)
            && thread.try_get_untracked() == owner.try_get_value()
    };
    let cancel = Callback::new(move |_: ()| {
        batch(move || {
            generation.update(|value| *value = value.wrapping_add(1));
            recording.update_value(|value| {
                value.take();
            });
            phase.set(DictationPhase::Idle);
            error.set(None);
        });
    });
    let stop = Callback::new(move |_: ()| {
        let Some(captured) = recording.try_update_value(Option::take).flatten() else {
            return;
        };
        // The Stop control is about to unmount. Keep focus inside the dialog.
        if let Some(button) = dismiss_button.get_untracked() {
            let _ = button.focus();
        }
        let audio = match captured.recorder.finish() {
            Ok(audio) => audio,
            Err(message) => {
                batch(move || {
                    error.set(Some(message.to_string()));
                    phase.set(DictationPhase::Idle);
                });
                return;
            }
        };
        let expected = generation.get_untracked();
        phase.set(DictationPhase::Transcribing);
        wasm_bindgen_futures::spawn_local(async move {
            let result = async {
                let mut url = format!(
                    "{}/api/local-tools/dictation?model=base_en&language=en",
                    crate::api::BASE_URL
                );
                if let Some(project) = captured.project {
                    url.push_str("&project=");
                    url.push_str(
                        &js_sys::encode_uri_component(&project)
                            .as_string()
                            .unwrap_or_default(),
                    );
                }
                let response = gloo_net::http::Request::post(&url)
                    .header("Content-Type", "audio/wav")
                    .header("x-bruhs-tool-grant", &captured.grant)
                    .body(audio)
                    .map_err(|error| error.to_string())?
                    .send()
                    .await
                    .map_err(|error| error.to_string())?;
                if !response.ok() {
                    return Err(response
                        .text()
                        .await
                        .unwrap_or_else(|_| "Local dictation failed".into()));
                }
                response
                    .json::<DictationTranscript>()
                    .await
                    .map_err(|error| error.to_string())
            }
            .await;
            if is_current(expected) {
                batch(move || {
                    phase.set(DictationPhase::Idle);
                    match result {
                        Ok(transcript) if !transcript.text.trim().is_empty() => {
                            on_text.run(transcript.text);
                        }
                        Ok(_) => {}
                        Err(message) => error.set(Some(message)),
                    }
                });
            }
        });
    });
    Effect::new(move |_| {
        if thread.get() != owner.get_value() {
            cancel.run(());
        }
    });

    let start = move |_| {
        if phase.get_untracked() != DictationPhase::Idle || error.get_untracked().is_some() {
            return;
        }
        if let Some(button) = mic.get_untracked() {
            let _ = button.focus();
        }
        generation.update(|value| *value = value.wrapping_add(1));
        let expected = generation.get_untracked();
        owner.set_value(thread.get_untracked());
        let project = active_project.get_untracked().map(|project| project.path);
        phase.set(DictationPhase::Starting);
        wasm_bindgen_futures::spawn_local(async move {
            let result = async {
                let permission: ToolGrant = request(
                    "POST",
                    "/api/local-tools/grants",
                    Some(&GrantRequest {
                        principal: "Composer dictation".into(),
                        scope: ToolScope::Dictation,
                    }),
                )
                .await?;
                if !is_current(expected) {
                    return Ok(None);
                }
                let recorder = super::voice_enroll::begin_voice_capture()
                    .await
                    .map_err(|error| error.to_string())?;
                Ok::<_, String>(Some(ComposerRecording {
                    recorder,
                    grant: permission.id,
                    project,
                }))
            }
            .await;
            // A browser prompt can resolve after cancellation or navigation.
            // Dropping its recorder immediately releases the microphone.
            if !is_current(expected) {
                return;
            }
            match result {
                Ok(Some(captured)) => {
                    recording.set_value(Some(captured));
                    phase.set(DictationPhase::Recording);
                    wasm_bindgen_futures::spawn_local(async move {
                        gloo_timers::future::TimeoutFuture::new(300_000).await;
                        if is_current(expected)
                            && phase.try_get_untracked() == Some(DictationPhase::Recording)
                        {
                            stop.run(());
                        }
                    });
                }
                Ok(None) => {}
                Err(message) => batch(move || {
                    error.set(Some(message));
                    phase.set(DictationPhase::Idle);
                }),
            }
        });
    };

    let open =
        Signal::derive(move || phase.get() != DictationPhase::Idle || error.with(Option::is_some));
    let is_recording = move || phase.get() == DictationPhase::Recording;
    view! {
        <button
            type="button"
            node_ref=mic
            data-composer-dictate=""
            aria-label="Dictate locally"
            aria-haspopup="dialog"
            aria-expanded=move || open.get().to_string()
            title="Dictate locally"
            class="composer-action bruhs-control inline-flex size-control shrink-0 items-center justify-center rounded-grape text-rambutan-400 transition-colors hover:bg-longan-800/50 hover:text-rambutan-100 cursor-pointer"
            class=("bg-lychee-500/20", is_recording)
            on:click=start
        >
            <crate::ui::Icon name="mic" size=16 />
        </button>
        <leptos::portal::Portal>
            <crate::ui::dialog::Dialog
                open=open
                on_close=cancel
                keep_open_on_backdrop=true
                label="Dictation"
                max_width="max-w-[min(25rem,calc(100vw-2rem))]"
            >
                <div class="flex flex-col gap-3 p-4">
                    <div class="flex items-center gap-3">
                        <div class=move || if is_recording() {
                            "flex size-8 shrink-0 items-center justify-center rounded-grape bg-lychee-500/20 text-lychee-300"
                        } else {
                            "flex size-8 shrink-0 items-center justify-center rounded-grape bg-longan-700 text-rambutan-300"
                        }>
                            <crate::ui::Icon name="mic" size=16 />
                        </div>
                        <h2 role="status" class="text-sm font-semibold text-rambutan-100">
                            {move || match phase.get() {
                                DictationPhase::Starting => "Starting microphone…",
                                DictationPhase::Recording => "Recording",
                                DictationPhase::Transcribing => "Transcribing…",
                                DictationPhase::Idle => "Dictation couldn’t finish",
                            }}
                        </h2>
                    </div>
                    <Show when=move || phase.get() == DictationPhase::Starting>
                        <p class="text-sm text-rambutan-300">"Allow microphone access if prompted."</p>
                    </Show>
                    {move || error.get().map(|message| view! {
                        <p class="max-h-32 overflow-y-auto text-sm text-rambutan-300" role="alert">{message}</p>
                    })}
                    <div class="flex flex-wrap justify-end gap-2">
                        <button
                            type="button"
                            node_ref=dismiss_button
                            class=crate::ui::button::button_class(ButtonVariant::Ghost, ButtonSize::Default, "")
                            on:click=move |_| cancel.run(())
                        >
                            {move || if phase.get() == DictationPhase::Idle { "Done" } else { "Cancel" }}
                        </button>
                        <Show when=is_recording>
                            <button
                                type="button"
                                data-composer-dictate-stop=""
                                class=crate::ui::button::button_class(ButtonVariant::Primary, ButtonSize::Default, "")
                                on:click=move |_| stop.run(())
                            >
                                "Stop and insert"
                            </button>
                        </Show>
                    </div>
                </div>
            </crate::ui::dialog::Dialog>
        </leptos::portal::Portal>
    }
}
