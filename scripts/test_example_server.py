"""Run the example server's Rust tests on a copy with a synthetic database.

The operator database in example/server/data is never read, changed or packaged."""
import argparse,json,shutil,subprocess
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
SERVER=ROOT/'example/server'
FAMILIES={'warrior':('fan',{'hp':20}),'mage':('line',{'regen':2}),'archer':('line',{'attack':2}),'rogue':('fan',{'defense':1})}
SLOTS=('weapon','shield','head','body','feet','accessory')

def at(map_id,x,y):return dict(map_id=map_id,x=x,y=y)

def fixture():
 """Smallest invented data set that covers every rule the server tests exercise."""
 items=[dict(id='potion',heal=30,max_stack=99),dict(id='village_badge',heal=0,max_stack=1),
  dict(id='mana_potion',heal=0,mp_heal=30,max_stack=99),dict(id='upgrade_stone',heal=0,max_stack=99)]
 for item in items:item.update(name='Test '+item['id'],description='Test item',icon='fixture')
 maps=[dict(id=n,name=f'Test map {n}',width=40,height=28,passages=[[0]*40 for _ in range(28)]) for n in range(1,6)]
 def monster(name,hp,attack,exp,spawns):
  return dict(id=name,name=name,character='fixture',hp=hp,attack=attack,exp=exp,move_ms=400,attack_ms=1000,
   respawn_ms=5000,aggro=4,leash=6,spawns=spawns)
 monsters=[monster('sprout',30,5,10,[at(1,14,7),at(1,18,10),at(1,22,8)]),monster('guardian',500,20,200,[at(5,20,14)])]
 def skill(name,**values):
  return dict(dict(id=name,name=name,icon='fixture',bonus=15,mp_cost=10,cooldown_ms=1200,range=3,motion='magic',motion_ms=360,hit_effect='magic'),**values)
 def element(name):return dict(cast=name,hit=name)
 skills=[skill('basic',bonus=0,mp_cost=0,cooldown_ms=600,range=1,motion='slash',motion_ms=240,hit_effect='spark'),
  skill('burst',particles=element('light')),
  skill('grenade',bonus=20,cooldown_ms=2000,motion='throw',motion_ms=400,hit_effect='spark',projectile=dict(flight_ms=400,delay_ms=1000,radius=1),particles=dict(explosion='fire')),
  skill('fire_wave',particles=element('fire')),skill('light_wave',range=5,particles=element('light')),
  skill('water_wave',bonus=12,mp_cost=8,particles=element('water'))]
 def rule(name,job='beginner',level=1,requires=None,damage=5,bonus=None,shape='fan'):
  return dict(id=name,job=job,level=level,max_rank=5,requires=requires,damage_per_rank=damage,passive=shape=='passive',bonus=bonus or {},shape=shape)
 rules=[rule('burst'),rule('grenade',shape='throw'),rule('fire_wave'),rule('light_wave',shape='line'),rule('water_wave')]
 for job,(shape,bonus) in FAMILIES.items():
  reach=5 if shape=='line' else 3
  skills+=[skill(job+'_1',bonus=25,mp_cost=15,range=reach),skill(job+'_2',bonus=50,mp_cost=25,range=reach),skill(job+'_3',bonus=0,mp_cost=0)]
  rules+=[rule(job+'_1',job,5,damage=8,shape=shape),rule(job+'_2',job+'2',20,job+'_1',8,shape=shape),rule(job+'_3',job,8,damage=0,bonus=bonus,shape='passive')]
 gains=dict(weapon={'attack':3},shield={'defense':1},head={'mp':5},body={'hp':20},feet={'defense':1},accessory={'attack':1,'mp':5})
 equipment=[dict(id=f'{slot}_{rank}',name=f'Test {slot} {rank}',description='Test equipment',icon='fixture',slot=slot,job='beginner',level=level,
   bonus={key:value*rank for key,value in gains[slot].items()},enhancement={'attack':2} if slot=='weapon' else {'hp':5,'defense':1},price=100*rank)
  for rank,level in ((1,1),(2,10)) for slot in SLOTS]
 quests=[dict(id=f'quest_{n:02}',name=f'Test quest {n}',description='Test quest',level=n,prerequisite=f'quest_{n-1:02}' if n>1 else None,
  monster='sprout',count=3,coins=80,exp=70,items={'potion':2,'upgrade_stone':1}) for n in range(1,11)]
 portals=[dict(id=f'to_{n}',name=f'Test portal {n}',level=5*(n-1),**{'from':at(1,12+2*n,16),'to':at(n,3,14)}) for n in range(2,6)]
 portals+=[dict(id=f'home_{n}',name=f'Test return {n}',level=1,**{'from':at(n,2,14),'to':at(1,12,15)}) for n in range(2,6)]
 def preset(name,shape):
  return dict(id=name,layers=[dict(shape=shape,count=8,emit_ms=100,delay_ms=0,life_ms=[200,400],speed=[10,40],angle=[-90,90],gravity=[0,10],
   spread=4,size=[1.0,0.1],spin=0,colors=[[255,255,255],[128,128,128]],blend=1,z=940,directional=False)])
 return dict(
  server=dict(bind='127.0.0.1:4100',max_clients=32,max_accounts=256,spawn=at(1,9,7),character='fixture',starting_items={'potion':2,'mana_potion':3}),
  items=items,maps=maps,monsters=monsters,skills=skills,
  npcs=[dict(id='guide',name='Test guide',character='fixture',position=at(1,9,8),dialogue='Test dialogue',reward={'potion':3,'village_badge':1})],
  growth=dict(max_level=30,base_hp=100,base_mp=50,base_attack=10,hp_per_level=20,mp_per_level=10,attack_per_level=2,exp_per_level=50,mp_regen=5),
  progression=dict(equipment=equipment,skills=rules,starter_equipment=[slot+'_1' for slot in SLOTS],
   enhancement_costs=[100,200,400,800,1600],enhancement_chances=[100,90,75,60,45],enhancement_material='upgrade_stone'),
  services=dict(quests=quests,portals=portals,shop={'potion':20,'mana_potion':25,'upgrade_stone':150},
   loot=[dict(monster='sprout',coins=10,material_chance=30,gear_chance=20,gear=[slot+'_2' for slot in SLOTS])]),
  particles=[preset('fire','flame'),preset('light','glow'),preset('water','drop')])

def prepare(output):
 """Copy only the tracked server sources and write the synthetic database next to them."""
 output.mkdir(parents=True,exist_ok=False)
 for name in ('Cargo.toml','Cargo.lock'):shutil.copy2(SERVER/name,output/name)
 for name in ('src','tests'):shutil.copytree(SERVER/name,output/name)
 (output/'data').mkdir()
 for name,value in fixture().items():
  (output/'data'/(name+'.json')).write_text(json.dumps(value,ensure_ascii=False,indent=1)+'\n',encoding='utf-8',newline='\n')
 return output

def main():
 parser=argparse.ArgumentParser(description=__doc__)
 parser.add_argument('output',type=Path,help='new folder for the test copy')
 parser.add_argument('--target-dir',type=Path,default=ROOT/'build/example-server-target',help='Cargo build cache')
 args=parser.parse_args()
 server=prepare(args.output.resolve())
 return subprocess.run(['cargo','test','--locked','--manifest-path',str(server/'Cargo.toml'),'--target-dir',str(args.target_dir.resolve())]).returncode

if __name__=='__main__':raise SystemExit(main())
