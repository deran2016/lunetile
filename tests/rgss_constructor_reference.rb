classes = ['RPG::Map','RPG::MapInfo','RPG::Event','RPG::Event::Page','RPG::Event::Page::Condition','RPG::Event::Page::Graphic','RPG::CommonEvent',
  'RPG::Actor','RPG::Animation','RPG::Animation::Frame','RPG::Animation::Timing','RPG::Armor',
  'RPG::AudioFile','RPG::Class','RPG::Class::Learning','RPG::Enemy','RPG::Enemy::Action',
  'RPG::EventCommand','RPG::Item','RPG::MoveCommand','RPG::MoveRoute','RPG::Skill',
  'RPG::State','RPG::System','RPG::System::TestBattler','RPG::System::Words','RPG::Tileset',
  'RPG::Troop','RPG::Troop::Member','RPG::Troop::Page','RPG::Troop::Page::Condition','RPG::Weapon']
convert = nil
convert = proc do |value|
  case value
  when Table
    [value.class.name,value.xsize,value.ysize,value.zsize,value._dump(0).unpack('H*')[0]]
  when Color,Tone,Rect
    [value.class.name,value._dump(0).unpack('H*')[0]]
  when Array
    value.collect { |item| convert.call(item) }
  when Hash
    value.keys.sort.collect { |key| [convert.call(key),convert.call(value[key])] }
  when Numeric,String,TrueClass,FalseClass,NilClass
    value
  else
    [value.class.name,value.instance_variables.collect { |name| name.to_s }.sort.collect { |name| [name,convert.call(value.instance_variable_get(name))] }]
  end
end
File.open('types-reference.txt','w') do |file|
  classes.each do |name|
    klass = name.split('::').inject(Object) { |parent,part| parent.const_get(part) }
    args = name == 'RPG::Map' ? [3,2] : name == 'RPG::Event' ? [2,3] : []
    file.puts(name + "\t" + convert.call(klass.new(*args)).inspect)
  end
end
