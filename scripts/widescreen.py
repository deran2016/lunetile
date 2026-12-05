"""Geometry patches applied only after migrate_project validates all stock source hashes."""
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]

RULES={name:[tuple(rule) for rule in rules] for name,rules in json.loads((ROOT/'src/runtime/migration_rules.json').read_text(encoding='utf-8'))['widescreen'].items()}

def adapt(name,text):
 changes=[]
 rules=list(RULES.get(name,[]))
 if name in ('Window_Item','Window_Skill','Window_EquipItem','Window_ShopSell'):
  rules.append(('index % 2 * (288 + 32)','index % 2 * (width / 2)'))
 for before,after in rules:
  if before not in text:raise ValueError(f'{name}: missing reviewed widescreen patch: {before}')
  if before==after:continue
  changes.append({'line':text[:text.index(before)].count('\n')+1,'before':before,'after':after,'reason':'widescreen-layout'})
  text=text.replace(before,after)
 if name=='Main':
  helper=(ROOT/'src/runtime/widescreen.rb').read_text(encoding='utf-8')+'\n'
  changes.append({'line':1,'before':'','after':helper,'reason':'widescreen-geometry-helpers'})
  text=helper+text
 return text,changes
