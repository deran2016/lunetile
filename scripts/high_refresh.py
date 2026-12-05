"""Reviewed stock source transformations for the fixed 120 Hz timing profile."""
import json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
RULES={name:[tuple(rule) for rule in rules] for name,rules in json.loads((ROOT/'src/runtime/migration_rules.json').read_text(encoding='utf-8'))['stock120'].items()}

def adapt(name,text):
 rules=list(RULES.get(name,[]))
 if name in ('Game_Screen','Game_Picture','Game_Map'):
  import re
  for line in text.splitlines():
   if re.fullmatch(r'\s+@\w*duration = duration',line):rules.append((line,line+' * 3'))
 # An identical duration assignment can occur in two methods; apply it once globally.
 rules=list(dict.fromkeys(rules))
 changes=[]
 for before,after in rules:
  if before not in text:raise ValueError(f'{name}: missing reviewed high-refresh patch: {before}')
  changes.append({'line':text[:text.index(before)].count('\n')+1,'before':before,'after':after,'reason':'stock120-timing'})
  text=text.replace(before,after)
 if name=='Main':
  helper=(ROOT/'src/runtime/stock_timing.rb').read_text(encoding='utf-8')+'\n'
  changes.append({'line':1,'before':'','after':helper,'reason':'stock120-settings-and-save-import'})
  text=helper+text
 return text,changes
