//! Apple's offline speech recognizer. Starting the audio engine is separate
//! from permission prompts so the caller can invalidate a background attempt.
use block2::RcBlock;
use bruhs_mobile_client::{ClientResult, Failure, FailureKind};
use objc2::{rc::Retained, runtime::Bool, AnyThread, MainThreadMarker};
use objc2_avf_audio::*;
use objc2_foundation::NSError;
use objc2_speech::*;
use std::ptr::NonNull;

fn error(message: &str) -> Failure {
    Failure::new(FailureKind::Invalid, message)
}
pub async fn authorize_dictation() -> ClientResult<()> {
    let (tx, rx) = async_channel::bounded(1);
    let permission = RcBlock::new(move |s: SFSpeechRecognizerAuthorizationStatus| {
        let _ = tx.try_send(s == SFSpeechRecognizerAuthorizationStatus::Authorized);
    });
    // SAFETY: the framework copies the block; it only sends a bool to the waiting UI.
    unsafe {
        SFSpeechRecognizer::requestAuthorization(&permission);
    }
    if rx.recv().await != Ok(true) {
        return Err(error("Allow speech recognition in Settings to dictate."));
    }
    let (tx, rx) = async_channel::bounded(1);
    let permission = RcBlock::new(move |b: Bool| {
        let _ = tx.try_send(b.as_bool());
    });
    // SAFETY: the singleton retains the callback for the permission request.
    // This older API also supports the app's iOS 15 deployment target.
    #[expect(deprecated, reason = "AVAudioApplication requires iOS 17")]
    unsafe {
        AVAudioSession::sharedInstance().requestRecordPermission(&permission);
    }
    if rx.recv().await != Ok(true) {
        return Err(error("Allow microphone access in Settings to dictate."));
    }
    Ok(())
}
pub struct Dictation {
    engine: Retained<AVAudioEngine>,
    audio: Retained<AVAudioSession>,
    request: Retained<SFSpeechAudioBufferRecognitionRequest>,
    task: Retained<SFSpeechRecognitionTask>,
    _recognizer: Retained<SFSpeechRecognizer>,
    listening: bool,
    result: async_channel::Receiver<ClientResult<String>>,
}
impl Dictation {
    pub fn start() -> ClientResult<Self> {
        MainThreadMarker::new().ok_or_else(|| error("Open the composer before dictating."))?;
        // SAFETY: Speech and AVFoundation objects are created on the main thread.
        // The audio callback only appends the supplied live PCM buffer to its retained
        // speech request. The result callback copies the transcription before returning.
        unsafe {
            let recognizer = SFSpeechRecognizer::init(SFSpeechRecognizer::alloc())
                .ok_or_else(|| error("No offline recognizer is available for this language."))?;
            if !recognizer.isAvailable() || !recognizer.supportsOnDeviceRecognition() {
                return Err(error(
                    "No offline recognizer is available for this language.",
                ));
            }
            let request = SFSpeechAudioBufferRecognitionRequest::new();
            request.setRequiresOnDeviceRecognition(true);
            request.setShouldReportPartialResults(false);
            let audio = AVAudioSession::sharedInstance();
            audio
                .setCategory_error(
                    AVAudioSessionCategoryRecord
                        .ok_or_else(|| error("Microphone recording is unavailable."))?,
                )
                .and_then(|()| audio.setActive_error(true))
                .map_err(|_| error("Could not activate the microphone."))?;
            let engine = AVAudioEngine::new();
            let input = engine.inputNode();
            let format = input.outputFormatForBus(0);
            if format.sampleRate() <= 0. || format.channelCount() == 0 {
                let _ = audio.setActive_error(false);
                return Err(error("No microphone input is available."));
            }
            let sink = request.clone();
            let tap = RcBlock::new(
                move |buffer: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| {
                    sink.appendAudioPCMBuffer(buffer.as_ref())
                },
            );
            input.installTapOnBus_bufferSize_format_block(
                0,
                1024,
                Some(&format),
                RcBlock::as_ptr(&tap),
            );
            let (tx, result) = async_channel::bounded(1);
            let response =
                RcBlock::new(move |r: *mut SFSpeechRecognitionResult, e: *mut NSError| {
                    if !e.is_null() {
                        let _ = tx.try_send(Err(error(
                            "On-device dictation ended without a transcript.",
                        )));
                    } else if let Some(r) = r.as_ref().filter(|r| r.isFinal()) {
                        let _ =
                            tx.try_send(Ok(r.bestTranscription().formattedString().to_string()));
                    }
                });
            let task = recognizer.recognitionTaskWithRequest_resultHandler(&request, &response);
            let session = Self {
                engine,
                audio,
                request,
                task,
                _recognizer: recognizer,
                listening: true,
                result,
            };
            session.engine.prepare();
            session
                .engine
                .startAndReturnError()
                .map_err(|_| error("The microphone could not start."))?;
            Ok(session)
        }
    }
    fn stop_audio(&mut self) {
        if self.listening {
            self.listening = false;
            // SAFETY: this session installed exactly one tap on bus zero; stop once.
            unsafe {
                self.engine.stop();
                self.engine.inputNode().removeTapOnBus(0);
                self.request.endAudio();
                let _ = self.audio.setActive_error(false);
            }
        }
    }
    pub async fn finish(mut self) -> ClientResult<String> {
        self.stop_audio();
        self.result
            .recv()
            .await
            .map_err(|_| error("The offline recognizer stopped."))?
    }
}
impl Drop for Dictation {
    fn drop(&mut self) {
        self.stop_audio();
        // SAFETY: cancellation is valid for both active and completed recognition tasks.
        unsafe {
            self.task.cancel();
        }
    }
}
