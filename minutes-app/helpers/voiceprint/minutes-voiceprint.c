// minutes-voiceprint: turns stretches of a 16 kHz mono wav into voice fingerprints (speaker embeddings).
//
// Usage: minutes-voiceprint <embedding-model.onnx> <file.wav> [start end]...
//   With no ranges, one fingerprint is made from the whole file. Times are in seconds.
// Output: one line per range, in order: "ok v1,v2,..." or "short" when there is too little audio.
// Exit codes: 0 ok, 1 bad arguments, 2 cannot read the wav, 3 cannot load the model.
#include <stdio.h>
#include <stdlib.h>
#include "sherpa-onnx/c-api/c-api.h"

static void one(const SherpaOnnxSpeakerEmbeddingExtractor *ex, int dim, const SherpaOnnxWave *w, double a, double b) {
  int n = w->num_samples;
  int s = (int)(a * w->sample_rate), e = (int)(b * w->sample_rate);
  if (s < 0) s = 0;
  if (e > n) e = n;
  if (e - s < w->sample_rate / 2) { printf("short\n"); return; }
  const SherpaOnnxOnlineStream *st = SherpaOnnxSpeakerEmbeddingExtractorCreateStream(ex);
  SherpaOnnxOnlineStreamAcceptWaveform(st, w->sample_rate, w->samples + s, e - s);
  SherpaOnnxOnlineStreamInputFinished(st);
  if (!SherpaOnnxSpeakerEmbeddingExtractorIsReady(ex, st)) { printf("short\n"); SherpaOnnxDestroyOnlineStream(st); return; }
  const float *v = SherpaOnnxSpeakerEmbeddingExtractorComputeEmbedding(ex, st);
  printf("ok ");
  for (int i = 0; i < dim; i++) printf(i ? ",%.6f" : "%.6f", v[i]);
  printf("\n");
  SherpaOnnxSpeakerEmbeddingExtractorDestroyEmbedding(v);
  SherpaOnnxDestroyOnlineStream(st);
}

int main(int argc, char **argv) {
  if (argc < 3 || (argc - 3) % 2 != 0) {
    fprintf(stderr, "usage: %s <model.onnx> <file.wav> [start end]...\n", argv[0]);
    return 1;
  }
  const SherpaOnnxWave *w = SherpaOnnxReadWave(argv[2]);
  if (!w) { fprintf(stderr, "cannot read %s\n", argv[2]); return 2; }
  SherpaOnnxSpeakerEmbeddingExtractorConfig cfg = {0};
  cfg.model = argv[1];
  cfg.num_threads = 4;
  cfg.provider = "cpu";
  const SherpaOnnxSpeakerEmbeddingExtractor *ex = SherpaOnnxCreateSpeakerEmbeddingExtractor(&cfg);
  if (!ex) { fprintf(stderr, "cannot load model %s\n", argv[1]); SherpaOnnxFreeWave(w); return 3; }
  int dim = SherpaOnnxSpeakerEmbeddingExtractorDim(ex);
  if (argc == 3) {
    one(ex, dim, w, 0, (double)w->num_samples / w->sample_rate);
  } else {
    for (int i = 3; i + 1 < argc; i += 2) one(ex, dim, w, atof(argv[i]), atof(argv[i + 1]));
  }
  fflush(stdout);
  SherpaOnnxDestroySpeakerEmbeddingExtractor(ex);
  SherpaOnnxFreeWave(w);
  return 0;
}
