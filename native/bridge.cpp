#include <ctranslate2/translator.h>
#include <cstdio>
#include <algorithm>
using namespace ctranslate2;
// Keep all STL allocations and exceptions on this side of the ABI.
extern "C" __declspec(dllexport) Translator* sl_open(const char* path, int spanish) noexcept {
  try {
    ReplicaPoolConfig cfg;
    cfg.num_threads_per_replica = 4;
    return new Translator(path, Device::CPU, spanish ? ComputeType::DEFAULT : ComputeType::INT8, {0}, false, cfg);
  } catch (const std::exception& e) { std::fprintf(stderr,"%s\n",e.what()); }
  catch (...) {}
  return nullptr;
}
extern "C" __declspec(dllexport) void sl_drop(Translator* model) noexcept {delete model;}
extern "C" __declspec(dllexport) int sl_run(Translator* model, const char* const* tokens,
 size_t n, int spanish, void (*emit)(void*,const char*,size_t), void* sink) noexcept {
 try {
  std::vector<std::vector<std::string>> batch(1);
  for(size_t i=0;i<n;++i) batch[0].emplace_back(tokens[i]);
  TranslationOptions opt;
  opt.beam_size=spanish?4:1;
  opt.no_repeat_ngram_size=spanish?4:0;
  opt.max_decoding_length=std::min<size_t>(320,n*3+8);
  auto out=model->translate_batch(batch,opt);
  for(const auto& s:out.at(0).hypotheses.at(0)) emit(sink,s.data(),s.size());
  return 1;
 } catch(const std::exception& e) { std::fprintf(stderr,"%s\n",e.what()); }
 catch(...) {}
 return 0;
}
