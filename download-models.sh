#!/bin/bash
# For accuracy experiments only: downloads the two large speech models into ./models.
# You do not need this to use Minutes. The app downloads the model it needs by itself.
cd "$(dirname "$0")" && mkdir -p models && cd models || exit 1
for m in ggml-large-v3-turbo.bin ggml-large-v3.bin; do
  echo "== $m =="
  curl -L --fail -C - --progress-bar -o "$m" "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/$m" || { echo "FAILED: $m"; exit 1; }
done
echo; ls -lh; echo "All downloads finished."
