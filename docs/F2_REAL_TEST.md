# F.2: the one real ElevenLabs test (owner runs it)

Exactly one Voice run, on the disposable scratch project, with your existing ElevenLabs key on the Free plan. No other generation, no retry, no plan change.

**Before you start**, both of these must be true. Studio checks them and refuses the paid run otherwise:
1. **The Explainroo isolation patch is merged into your production checkout,** after you have reviewed the diff and approved it. Studio proves both switches work before any paid run (`EXPLAINROO_ENV_FILES=0` keeps `.env` key files out; `EXPLAINROO_ELEVENLABS_RETRIES=0` means each request is sent once).
2. **Studio 0.16.1 is installed.** 0.16.0 must not be used for this test: it does not require the no-retry switch.

## 1. Install Studio 0.16.1

```bash
cd ~/Projects/AI-Video-Projects/explainroo-studio/src-tauri/target/release/bundle/deb
sudo apt install "./Explainroo Studio_0.16.1_amd64.deb"
```

Start **Explainroo Studio** from the app menu. Then, in **Diagnostics**, check that the Explainroo folder is `~/Projects/AI-Video-Projects/explainroo` and that it shows as found.

## 2. Add the scratch project

**Projects › Add existing…**, then choose:

`~/Projects/AI-Video-Projects/studio-scratch/elevenlabs-first-test`

It has one scene with one sentence (66 characters): *"This is a short test of the ElevenLabs voice in Explainroo Studio."*

## 3. Save your ElevenLabs key

**Settings › Provider keys › ElevenLabs › Add key**: paste the key, then **Check and save**.
- The check is free: it lists your voices.
- You should see **Saved and checked**.
- The key goes only into your system keyring. It is never shown again or written to a file.

## 4. Choose a voice

On the same card, open **Voices**.
- Choose one of ElevenLabs' **default voices**. The Free plan does not allow Voice Library voices through the API; if a voice is refused, the run fails without generating audio.
- Click **Copy setting** next to it.

## 5. Set the voice in the scratch project

1. Open the scratch project, then **Files › video.json**.
2. Replace the line
   ```json
   "voice": "af_heart",
   ```
   with the copied setting followed by a comma, for example:
   ```json
   "voice": { "provider": "elevenlabs", "id": "<the id you copied>" },
   ```
3. Click **Save**. Studio backs up the previous version first.

## 6. Allow paid voices

**Settings › Paid voices › Allowed with confirmation**, then confirm the dialog.

## 7. Run Voice exactly once

1. Open the scratch project and its production card, and click **Run Voice**.
2. Under **Before running, confirm:**, tick the paid-voice confirmation, then start the run.
3. The console should say:
   - `Key passed to this run only: ELEVENLABS_API_KEY`
   - `Isolated run: Explainroo reads no .env key files`
   - `ElevenLabs requests are sent once, never retried`
4. **Do not run it again**, whatever the outcome. If it fails (for example quota, a refused voice, or a busy answer), stop and tell me. Nothing is retried automatically.

## 8. Afterwards

1. Set **Paid voices** back to **Blocked**.
2. Tell me the run finished. I will then report, read-only:
   - **Characters bought:** from Explainroo's history of the scratch project, also shown on the project's spend line.
   - **Your credit use:** the ElevenLabs usage page shows it; the multilingual v2 model normally uses about one credit per character.
   - **Audio:** the location of the generated narration (`build/voice/intro.wav` in the scratch project), a playback check and its duration.
   - **In Studio:** that the run is recorded as verified, with the spend shown.

**Optional:** remove the key afterwards (**Provider keys › Remove**) if you don't want Studio to keep it.
