from pathlib import Path
import sys, re, base64, html, functools
root=Path(__file__).resolve().parent/'SlovoLocal'
sys.path.insert(0,str(root.parent/'runtime'/'packages'))
config=(root.parent/'settings.txt').read_text(encoding='utf-8-sig').split()
active=[c for c in ('en','de','fr','es') if c in config]
import ctranslate2 as ct, sentencepiece as sp
from langdetect import DetectorFactory
from langdetect.detector_factory import PROFILES_DIRECTORY
from subword_nmt.apply_bpe import BPE

factory=DetectorFactory()
factory.seed=0
import json
from langdetect.utils.lang_profile import LangProfile
for i,code in enumerate(active):
    factory.add_profile(LangProfile(**json.loads((Path(PROFILES_DIRECTORY)/code).read_text('utf8'))),i,len(active))

def detect(text):
    if len(active)==1:return active[0]
    if re.search('[а-яё]',text,re.I):return 'skip'
    if not re.search('[a-zÀ-ÿ]',text,re.I):return 'skip'
    if text.lower().strip(' .!?') in ('hola','gracias','buenos días'):return 'es'
    if text.lower().strip(' .!?') in ('bonjour','merci','salut'):return 'fr'
    if text.lower().strip(' .!?') in ('hallo','danke','guten tag'):return 'de'
    if len(text)<8 and text.isascii():return 'en'
    d=factory.create()
    d.append(text)
    return d.detect()

class Model:
    def __init__(self,code):
        path=root/('translate-en_ru-1_7' if 'lite' in config else 'translate-en_ru-1_9') if code=='en' else next(root.glob('translate-'+code+'_*'))
        self.engine=ct.Translator(str(path/'model'),compute_type='default' if code=='es' else 'int8',intra_threads=4)
        self.bpe=code=='es'
        if self.bpe:
            with (path/'bpe.model').open(encoding='utf8') as f:self.tok=BPE(f)
        else:self.tok=sp.SentencePieceProcessor(model_file=str(path/'sentencepiece.model'))
    def run(self,text):
        result=[]
        for line in re.split(r'(?<=[.!?])\s+|\n+',text.strip()):
            if not line:continue
            if self.bpe:
                tokens=self.tok.process_line(re.sub(r'([^\w\s])',r' \1 ',line)).split()
            else:tokens=self.tok.encode(line,out_type=str)
            while tokens:
                n=min(180,len(tokens))
                if n<len(tokens):
                    n=next((i for i in range(n,110,-1) if tokens[i].startswith('▁') or (self.bpe and not tokens[i-1].endswith('@@'))),n)
                out=self.engine.translate_batch([tokens[:n]],beam_size=4 if self.bpe else 1,max_decoding_length=min(320,n*3+8),no_repeat_ngram_size=4 if self.bpe else 0)[0].hypotheses[0]
                tokens=tokens[n:]
                result.append(html.unescape(' '.join(out).replace('@@ ','').replace(' .','.')) if self.bpe else self.tok.decode(out).replace('▁',' ').strip())
        return ' '.join(result)

@functools.lru_cache(maxsize=1)
def bridge(code):return Model(code)
ru=None
for line in sys.stdin:
    try:
        code,data=line.strip().split(':',1)
        text=base64.b64decode(data).decode()
        if code=='auto':code=detect(text)
        if code not in active:
            print('skip:',flush=True)
            continue
        if code!='en':text=bridge(code).run(text)
        else:bridge.cache_clear()
        if ru is None:ru=Model('en')
        print(code+':'+base64.b64encode(ru.run(text).encode()).decode(),flush=True)
    except Exception as exc:
        print(str(exc),file=sys.stderr)
        print('error:',flush=True)





