//! Experimental desktop cutout rig. Joint coordinates are in artwork pixels.
use egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use procraft_core::CanvasSession;

#[derive(Clone, PartialEq)]
struct Bone { layer: u64, name: String, parent: Option<usize>, joint: Pos2, tip: Pos2 }
struct Drag;
#[derive(Default)]
pub struct Rig { enabled: bool, pose: bool, bones: Vec<Bone>, selected: Option<usize>, bind_parent: Option<usize>, drag: Option<Drag>, message: String, animation: Option<Animation>, undo: Vec<Vec<Bone>>, redo: Vec<Vec<Bone>>, previous: Vec<Bone>, backup_serial: u64, thickness: f32, hidden: std::collections::BTreeSet<usize>, locked: std::collections::BTreeSet<usize>, rename: Option<usize> }
fn rotated(p: Pos2, origin: Pos2, angle: f32) -> Pos2 {
    let d = p-origin; let (s,c)=angle.sin_cos(); origin+vec2(c*d.x-s*d.y,s*d.x+c*d.y)
}
impl Rig {
    pub fn show(&mut self, ctx: &egui::Context, session: &CanvasSession, rect: Rect, allowed: bool) {
        if !allowed { self.animation=None; if self.drag.take().is_some() {session.transform_end(false);} self.enabled=false; return; }
        let view=session.view_matrix();
        let Ok([a,b,c,d,e,f])= <[f32;6]>::try_from(view.as_slice()) else {return;};
        let det=a*d-b*c; if det.abs()<1e-8 {return;}
        let scale=ctx.pixels_per_point();
        let screen=|p:Pos2| pos2(a*p.x+c*p.y+e,b*p.x+d*p.y+f)/scale;
        let canvas=|p:Pos2| {let x=p.x*scale-e;let y=p.y*scale-f;pos2((d*x-c*y)/det,(-b*x+a*y)/det)};
        if self.enabled && self.animation.is_none() {
            let painter=ctx.layer_painter(egui::LayerId::new(egui::Order::Middle,egui::Id::new("rig skeleton"))).with_clip_rect(rect);
            for (i,bone) in self.bones.iter().enumerate() {
                if self.hidden.contains(&i){continue;} let joint=screen(bone.joint);let tip=screen(bone.tip);
                let color=if self.selected==Some(i){Color32::YELLOW}else{[Color32::LIGHT_BLUE,Color32::LIGHT_GREEN,Color32::LIGHT_RED,Color32::KHAKI][bone.parent.unwrap_or(i)%4]};
                painter.line_segment([joint,tip],egui::Stroke::new(self.thickness.max(1.0),color));
                if let Some(parent)=bone.parent.and_then(|p|self.bones.get(p)){painter.line_segment([screen(parent.joint),joint],egui::Stroke::new(1.0,color));}
                painter.circle_filled(joint,6.0,color);painter.circle_stroke(tip,7.0,egui::Stroke::new(2.0,color));
            }
            // Only the handles claim pointer input; ordinary canvas navigation remains available.
            for i in 0..self.bones.len() {
                if self.hidden.contains(&i)||self.locked.contains(&i){continue;} for tip in [false,true] {
                    let Some(bone)=self.bones.get(i) else {continue;};
                    let point=screen(if tip {bone.tip}else{bone.joint});
                    if !rect.contains(point) {continue;}
                    egui::Area::new(egui::Id::new(("rig handle",i,tip))).order(egui::Order::Middle).fixed_pos(point-Vec2::splat(10.0)).show(ctx,|ui|{
                        let (_,r)=ui.allocate_exact_size(Vec2::splat(20.0),egui::Sense::click_and_drag());
                        if r.clicked() || r.drag_started(){self.selected=Some(i);}
                        if !self.pose {
                            if r.dragged() && let Some(p)=r.interact_pointer_pos() && let Some(b)=self.bones.get_mut(i) {
                                let p=canvas(p); if tip {b.tip=p;} else {let delta=p-b.joint;b.joint=p;b.tip+=delta;}
                            }
                        }
                    });
                }
            }

        }
        let rig_screen = ctx.content_rect();
        let rig_height = (rig_screen.height() - 80.0).max(80.0);
        egui::Window::new("Experimental Rig")
            .id(egui::Id::new("experimental_rig_v081"))
            .default_pos(rig_screen.min + vec2(75.0, 35.0))
            .default_width(300.0).default_height(rig_height.min(520.0))
            .max_height(rig_height).resizable(true).collapsible(true)
            .vscroll(true).show(ctx,|ui|{
            if ui.checkbox(&mut self.enabled,"Enable rig").changed() && !self.enabled && self.drag.take().is_some(){session.transform_end(false);}
            if !self.enabled{return;}
            if self.animation.is_none() && self.drag.is_none() && !self.bones.is_empty() && ui.button("Open Rig Animation").clicked() {
                match Animation::capture(ctx, session, &self.bones) { Ok(a)=>self.animation=Some(a), Err(e)=>self.message=e }
            }
            ui.add_enabled_ui(self.drag.is_none() && self.animation.is_none(),|ui|{
                self.pose=false;
                ui.horizontal(|ui|{
                    if ui.button("Undo bones").clicked(){if let Some(b)=self.undo.pop(){self.redo.push(self.bones.clone());self.bones=b;self.previous=self.bones.clone();self.selected=None;self.bind_parent=None;self.hidden.clear();self.locked.clear();}}
                    if ui.button("Redo bones").clicked(){if let Some(b)=self.redo.pop(){self.undo.push(self.bones.clone());self.bones=b;self.previous=self.bones.clone();self.selected=None;self.bind_parent=None;self.hidden.clear();self.locked.clear();}}
                });
                ui.add(egui::Slider::new(&mut self.thickness,1.0..=10.0).text("Bone thickness"));
                ui.label("Recovery backups: temporary directory / RigCraft-recovery");
                ui.label("Place joints here. Pose safely in Rig Animation (original pixels preserved).");
                egui::ComboBox::from_id_salt("rig_bind_parent").selected_text(self.bind_parent.and_then(|i|self.bones.get(i)).map(|b|b.name.as_str()).unwrap_or("None (root)")).show_ui(ui,|ui|{
                    ui.selectable_value(&mut self.bind_parent,None,"None (root)");
                    for (i,b) in self.bones.iter().enumerate(){ui.selectable_value(&mut self.bind_parent,Some(i),format!("{}: {}",i+1,b.name));}
                });
                if ui.button("Bind current layer").clicked(){
                    if let Some(layer)=session.layers().into_iter().find(|l|l.current && l.visible && !l.locked && !l.text && l.plugin_kind.is_none() && matches!(l.kind,procraft_core::LayerType::Paint | procraft_core::LayerType::Group)) {
                        if self.bones.iter().any(|b|b.layer==layer.id){self.message="Layer already bound".into();}
                        else {let joint=canvas(rect.center());let tip=canvas(rect.center()+vec2(0.0,65.0));self.bones.push(Bone{layer:layer.id,name:layer.name,parent:self.bind_parent,joint,tip});self.selected=Some(self.bones.len()-1);self.message.clear();}
                    } else {self.message="Select an unlocked visible paint layer or group".into();}
                }
                if ui.button("Save skeleton").clicked(){if let Some(path)=rfd::FileDialog::new().set_file_name("skeleton.rigbones").save_file(){let mut data=String::from("RIGBONES1\n");for b in &self.bones{data+=&format!("{} {} {} {} {} {}\n",b.layer,b.parent.map(|p|p as i64).unwrap_or(-1),b.joint.x,b.joint.y,b.tip.x,b.tip.y);}self.message=match std::fs::write(path,data){Ok(())=>"Skeleton saved".into(),Err(e)=>e.to_string()};}}
                if ui.button("Load skeleton").clicked(){if let Some(path)=rfd::FileDialog::new().pick_file(){let result=(||->Result<Vec<Bone>,String>{let data=std::fs::read_to_string(path).map_err(|e|e.to_string())?;let mut lines=data.lines();if lines.next()!=Some("RIGBONES1"){return Err("Invalid skeleton".into());}let layers=session.layers();let mut bones:Vec<Bone>=Vec::new();for line in lines{let v:Vec<_>=line.split_whitespace().collect();if v.len()!=6{return Err("Invalid bone".into());}let layer=v[0].parse::<u64>().map_err(|e|e.to_string())?;let parent=v[1].parse::<i64>().map_err(|e|e.to_string())?;if parent < -1 || parent>=bones.len() as i64 || bones.iter().any(|b|b.layer==layer){return Err("Invalid hierarchy".into());}let l=layers.iter().find(|l|l.id==layer).ok_or("Layer missing; open original artwork")?;let p=v[2..].iter().map(|x|x.parse::<f32>()).collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;if p.iter().any(|x|!x.is_finite()){return Err("Invalid coordinates".into());}bones.push(Bone{layer,name:l.name.clone(),parent:if parent<0{None}else{Some(parent as usize)},joint:pos2(p[0],p[1]),tip:pos2(p[2],p[3])});}Ok(bones)})();match result{Ok(b)=>{self.bones=b;self.selected=None;self.bind_parent=None;self.message="Skeleton loaded".into();},Err(e)=>self.message=e}}}
                if ui.button("Clear parent selection").clicked(){self.bind_parent=None;}
                ui.label(format!("Bones ({})", self.bones.len()));
                egui::ScrollArea::vertical().id_salt("rig_bone_list_v081").max_height(180.0).auto_shrink([false,true]).show(ui, |ui| {
                    for (i,b) in self.bones.iter().enumerate(){let r=ui.selectable_label(self.selected==Some(i),format!("{}: {} (parent {:?})",i+1,b.name,b.parent.map(|p|p+1)));if r.clicked(){self.selected=Some(i);}if r.double_clicked(){self.selected=Some(i);self.rename=Some(i);}}
                });
                if let Some(i)=self.selected.filter(|&i|i<self.bones.len()) {
                    if self.rename==Some(i){ui.text_edit_singleline(&mut self.bones[i].name);if ui.button("Done renaming").clicked(){self.rename=None;}}
                    let mut hidden=self.hidden.contains(&i);if ui.checkbox(&mut hidden,"Hide bone handles").changed(){if hidden{self.hidden.insert(i);}else{self.hidden.remove(&i);}}
                    let mut locked=self.locked.contains(&i);if ui.checkbox(&mut locked,"Lock bone handles").changed(){if locked{self.locked.insert(i);}else{self.locked.remove(&i);}}
                    if ui.button("Mirror joint and tip around canvas view center").clicked() && !locked {let x=canvas(rect.center()).x;self.bones[i].joint.x=2.0*x-self.bones[i].joint.x;self.bones[i].tip.x=2.0*x-self.bones[i].tip.x;}
                    let mut parent=self.bones[i].parent;
                    ui.label(format!("Edit parent of {}",self.bones[i].name));
                    egui::ComboBox::from_id_salt("rig_edit_parent").selected_text(parent.and_then(|p|self.bones.get(p)).map(|b|b.name.as_str()).unwrap_or("None (root)")).show_ui(ui,|ui|{
                        ui.selectable_value(&mut parent,None,"None (root)");
                        for (p,b) in self.bones.iter().take(i).enumerate(){ui.selectable_value(&mut parent,Some(p),format!("{}: {}",p+1,b.name));}
                    });
                    if parent!=self.bones[i].parent {self.bones[i].parent=parent;self.message="Parent updated".into();}
                }
                if ui.button("Clear rig (keeps artwork)").clicked(){self.bones.clear();self.hidden.clear();self.locked.clear();self.rename=None;self.selected=None;self.bind_parent=None;}
            });
            ui.label(&self.message);
        });
        if self.bones!=self.previous && !ctx.input(|i|i.pointer.any_down()) {
            self.undo.push(self.previous.clone());if self.undo.len()>64{self.undo.remove(0);}self.redo.clear();self.previous=self.bones.clone();
            if !self.bones.is_empty(){let result=(||->std::io::Result<()> {let dir=std::env::temp_dir().join("RigCraft-recovery");std::fs::create_dir_all(&dir)?;let mut data=String::from("RIGBONES1\n");for b in &self.bones{data+=&format!("{} {} {} {} {} {}\n",b.layer,b.parent.map(|p|p as i64).unwrap_or(-1),b.joint.x,b.joint.y,b.tip.x,b.tip.y);}let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();self.backup_serial+=1;std::fs::write(dir.join(format!("{}-{stamp}-{}.rigbones",std::process::id(),self.backup_serial)),data)})();if let Err(e)=result{self.message=format!("Recovery backup failed: {e}");}}
        }
        if !self.enabled { self.animation=None; }
        if let Some(a)=self.animation.as_mut() { if !a.show(ctx) { self.animation=None; } }
    }
}


// The animation owns immutable textures; preview never writes to the document.
struct Sprite { layer: u64, name: String, bone: usize, texture: egui::TextureHandle, min: Pos2, max: Pos2, opacity: f32, pixels: Vec<u8> }
#[derive(Clone, Default)]
struct LabLayer { pin: [f32; 4], depth: f32, particles: f32, mask: f32, tint: f32, hidden: bool }
#[derive(Clone)]
struct LabScene { name: String, keys: std::collections::BTreeMap<u32, Vec<f32>>, tracks: std::collections::BTreeMap<usize,std::collections::BTreeMap<u32,f32>>, length: u32, fps: u32 }
struct Animation {
    node_order: Vec<usize>, queue: Vec<(std::path::PathBuf,bool)>, thumbnail: Option<egui::TextureHandle>,

    chaos: [f32; 6], chaos_layers: std::collections::BTreeMap<u64,[f32;6]>, pins: std::collections::BTreeMap<u64,Vec<[f32;4]>>, pose_mix: f32, recording: bool, chaos_undo: Vec<std::collections::BTreeMap<u64,[f32;6]>>,

    lab: std::collections::BTreeMap<u64,LabLayer>, lab_edit: LabLayer, scenes: Vec<LabScene>, scene_name: String, pose_name: String, named_poses: Vec<(String,Vec<f32>)>, recovery: Option<std::path::PathBuf>, recovery_at: f64,

    advanced: Vec<[f32; 8]>, order_keys: std::collections::BTreeMap<(usize,u32),i32>, hidden_keys: std::collections::BTreeMap<(usize,u32),bool>, beat_offset: f32,
    fun: [f32; 10],
    targets: std::collections::BTreeSet<u64>, scoped: bool, layer_fx: std::collections::BTreeMap<u64,[f32;8]>, edit_fx: [f32;8], draft_preview: bool,
    extras: Vec<[f32;4]>, selected_keys: std::collections::BTreeSet<u32>, key_drag: Option<u32>, zoom_t: f32, glow: f32, gradient: f32, smear: f32, mouse_follow: bool, path_view: bool, preview_only: bool,
    stripe: bool,
    stripe_minutes: u64,
    stripe_last_reminder: Option<std::time::Instant>,
    expanded: bool,
    studio: [f32; 12], studio_keys: std::collections::BTreeMap<u32,[f32;12]>, studio_preview: Option<egui::TextureHandle>, beats: Vec<u32>,
    frequency: f32, amplitude: f32, phase: f32, steps: u32, pingpong: bool, bpm: f32, auto_key: bool,
    tracks: std::collections::BTreeMap<usize,std::collections::BTreeMap<u32,f32>>,
    segment_curves: std::collections::BTreeMap<(usize,u32),[f32;9]>, property: usize, curve_clip: Option<[f32;9]>,
    ik: bool, mesh_strength: f32, waveform: Vec<f32>, limits: Vec<[f32;2]>, continuous_audio: bool, clipboard: Option<Vec<f32>>, track: usize, graph: bool, skeleton: bool, curve: [f32; 2], curve_x: [f32; 2], graph_drag: Option<usize>, spring: f32, damping: f32, poses: Vec<Vec<f32>>, audio: Option<std::path::PathBuf>, audio_player: Option<std::process::Child>, easing: usize, onion: bool, status: String, bones: Vec<Bone>, sprites: Vec<Sprite>, size: Vec2,
    keys: std::collections::BTreeMap<u32, Vec<f32>>, angles: Vec<f32>,
    frame: u32, length: u32, fps: u32, playing: bool, clock: f64, start_frame: u32, looping: bool,
}
impl Animation {
    fn capture(ctx: &egui::Context, session: &CanvasSession, bones: &[Bone]) -> Result<Self,String> {
        let mut sprites=Vec::new(); let mut size=Vec2::ZERO;
        // Layer list is top-to-bottom; draw bottom-to-top.
        let layers=session.layers();
        for l in layers.iter().rev() {
            if !matches!(l.kind,procraft_core::LayerType::Paint) || l.text || l.plugin_kind.is_some() {continue;}
            let mut at=Some(l.id);let mut owner=None;let mut visible=true;let mut opacity=1.0_f32;
            for _ in 0..=layers.len() {
                let Some(id)=at else {break;};
                let Some(node)=layers.iter().find(|n|n.id==id) else {break;};
                if owner.is_none(){owner=bones.iter().position(|b|b.layer==id);}
                visible &= node.visible;opacity *= node.opacity;at=node.parent;
            }
            let Some(bone)=owner else {continue;};
            if !visible {continue;}
            let (w,h,rgba)=session.rig_preview_pixels(l.id).ok_or_else(||format!("Cannot read {}",l.name))?;
            size=vec2(w as f32,h as f32);
            let (mut x0,mut y0,mut x1,mut y1)=(w,h,0,0);
            for y in 0..h { for x in 0..w { if rgba[((y as usize*w as usize+x as usize)*4)+3]!=0 {x0=x0.min(x);y0=y0.min(y);x1=x1.max(x+1);y1=y1.max(y+1);} } }
            if x0>=x1 || y0>=y1 {continue;}
            let mut crop=Vec::new();
            for y in y0..y1 {let start=(y as usize*w as usize+x0 as usize)*4;let end=start+(x1-x0) as usize*4;crop.extend_from_slice(&rgba[start..end]);}
            let image=egui::ColorImage::from_rgba_premultiplied([(x1-x0) as usize,(y1-y0) as usize],&crop);
            let texture=ctx.load_texture(format!("rig sprite {}",l.id),image,egui::TextureOptions::LINEAR);
            sprites.push(Sprite{layer:l.id,name:l.name.clone(),bone,texture,min:pos2(x0 as f32,y0 as f32),max:pos2(x1 as f32,y1 as f32),opacity,pixels:crop});
        }
        if sprites.is_empty() {return Err("No visible paint pixels in bound layers or groups".into());}
        let angles=vec![0.0;bones.len()*5];let mut keys=std::collections::BTreeMap::new();keys.insert(0,angles.clone());
        Ok(Self{node_order:(0..6).collect(),queue:Vec::new(),thumbnail:None,chaos:[0.0;6],chaos_layers:Default::default(),pins:Default::default(),pose_mix:0.5,recording:false,chaos_undo:Vec::new(),lab:Default::default(),lab_edit:LabLayer{pin:[0.5,0.5,0.0,0.0],..Default::default()},scenes:Vec::new(),scene_name:"Scene 1".into(),pose_name:"Pose".into(),named_poses:Vec::new(),recovery:None,recovery_at:0.0,advanced:vec![[0.0;8];bones.len()],order_keys:Default::default(),hidden_keys:Default::default(),beat_offset:0.0,extras:vec![[0.0,0.0,0.0,1.0];bones.len()],selected_keys:Default::default(),key_drag:None,zoom_t:1.0,glow:0.0,gradient:0.0,smear:0.0,mouse_follow:false,path_view:false,preview_only:false,fun:[0.0;10],targets:Default::default(),scoped:false,layer_fx:Default::default(),edit_fx:[0.0;8],draft_preview:false,stripe:true,stripe_minutes:10,stripe_last_reminder:None,expanded:false,studio:[0.,0.,1.,0.,1.,0.,0.,0.,0.,0.,0.,0.],studio_keys:Default::default(),studio_preview:None,beats:Vec::new(),frequency:4.0,amplitude:0.5,phase:0.0,steps:5,pingpong:false,bpm:120.0,auto_key:false,tracks:Default::default(),segment_curves:Default::default(),property:0,curve_clip:None,ik:false,mesh_strength:0.0,waveform:Vec::new(),limits:vec![[-360.0,360.0];bones.len()],continuous_audio:true,clipboard:None,track:0,graph:true,skeleton:true,curve:[0.25,0.75],curve_x:[0.33333334,0.6666667],graph_drag:None,spring:0.0,damping:5.0,poses:Vec::new(),audio:None,audio_player:None,easing:0,onion:false,status:String::new(),bones:bones.to_vec(),sprites,size,keys,angles,frame:0,length:24,fps:12,playing:false,clock:0.0,start_frame:0,looping:true})
    }
    fn sample(&mut self) {
        let a=self.keys.range(..=self.frame).next_back();let b=self.keys.range(self.frame..).next();
        match (a,b) {
            (Some((fa,va)),Some((fb,vb))) if fa!=fb=>{let t=(self.frame-*fa) as f32/(*fb-*fa) as f32;let t=self.ease(t);self.angles=va.iter().zip(vb).map(|(a,b)|a+(b-a)*t).collect();},
            (Some((_,v)),_)|(_,Some((_,v)))=>self.angles=v.clone(),_=>self.angles.fill(0.0),
        }
        for (&k,track) in &self.tracks {
            if k>=self.angles.len(){continue;}
            let a=track.range(..=self.frame).next_back();let b=track.range(self.frame..).next();
            self.angles[k]=match(a,b){(Some((&fa,&va)),Some((&fb,&vb))) if fa!=fb=>{let t=(self.frame-fa) as f32/(fb-fa) as f32;let e=self.segment_curves.get(&(k,fa)).copied().unwrap_or_else(||self.curve_settings());va+(vb-va)*Self::eval_curve(t,e)},(Some((_,&v)),_)|(_,Some((_,&v)))=>v,_=>self.angles[k]};
        }
    }
    fn curve_settings(&self)->[f32;9]{[self.easing as f32,self.curve_x[0],self.curve_x[1],self.curve[0],self.curve[1],self.frequency,self.amplitude,self.phase,self.damping]}
    fn eval_curve(t:f32,c:[f32;9])->f32 {
        if t<=0.0{return 0.0;}if t>=1.0{return 1.0;}
        let wave=(t*c[5]*std::f32::consts::TAU+c[7]).sin();
        match c[0] as usize {0=>t,1=>t*t,2=>1.0-(1.0-t).powi(2),3=>t*t*(3.0-2.0*t),4=>(t*c[5].max(1.0)).floor()/c[5].max(1.0),5=>{let u=t-1.0;1.0+2.70158*u*u*u+1.70158*u*u},6|9=>1.0-(-c[8]*t).exp()*(t*c[5]*std::f32::consts::TAU).cos(),7=>{let (n,d)=(7.5625,2.75);if t<1.0/d {n*t*t} else if t<2.0/d {n*(t-1.5/d).powi(2)+0.75} else if t<2.5/d {n*(t-2.25/d).powi(2)+0.9375} else {n*(t-2.625/d).powi(2)+0.984375}},8=>{let bez=|u:f32,a:f32,b:f32|{let v=1.0-u;3.0*v*v*u*a+3.0*v*u*u*b+u*u*u};let(mut lo,mut hi)=(0.0,1.0);for _ in 0..22{let m=(lo+hi)*0.5;if bez(m,c[1],c[2])<t{lo=m}else{hi=m}}bez((lo+hi)*0.5,c[3],c[4])},10=>t+c[6]*wave*(std::f32::consts::PI*t).sin(),11=>t+c[6]*(wave*0.6+(t*c[5]*17.0+c[7]).sin()*0.4)*(std::f32::consts::PI*t).sin(),12=>t-c[6]*(std::f32::consts::TAU*t).sin(),_=>t}
    }
    fn ease(&self,t:f32)->f32 {
        let mut c=self.curve_settings();if self.easing==4{c[5]=self.steps as f32;}Self::eval_curve(t,c)
    }
    fn studio_values(&self)->[f32;12] {
        let a=self.studio_keys.range(..=self.frame).next_back(); let b=self.studio_keys.range(self.frame..).next();
        match (a,b) { (Some((&fa,va)),Some((&fb,vb))) if fa!=fb => {let t=self.ease((self.frame-fa) as f32/(fb-fa) as f32);std::array::from_fn(|i|va[i]+(vb[i]-va[i])*t)}, (Some((_,v)),_)|(_,Some((_,v)))=>*v,_=>self.studio }
    }
    fn camera(&self,p:Pos2,e:[f32;12])->Pos2 {let t=self.frame as f32;let c=pos2(self.size.x*0.5,self.size.y*0.5);rotated(c+(p-c)*e[2].clamp(0.1,4.0),c,e[3].to_radians())+vec2(e[0]+e[10]*(t*2.31).sin(),e[1]+e[10]*(t*3.17).cos())}
    fn funsies_pixels(&self,out:&mut image::RgbaImage) {
        let (w,h)=out.dimensions();
        if self.fun[4..].iter().any(|v|*v>0.0) {
            let base=out.clone(); let f=self.frame as f32;
            for y in 0..h {for x in 0..w {
                let block=(self.fun[7] as u32).max(1);
                let dx=(self.fun[4]*(y as f32*0.21+f*1.7).sin()) as i32;
                let sx=((x/block*block) as i32+dx).clamp(0,w as i32-1) as u32;
                let sy=y/block*block;
                let mut p=*base.get_pixel(sx,sy);
                if self.fun[5]>0.0 && p[3]>0 {let t=(f*self.fun[5]*0.1).sin()*0.5+0.5; let q=p.0; for c in 0..3 {p[c]=(q[c] as f32*(1.0-t)+q[(c+1)%3] as f32*t) as u8;}}
                if p[3]==0 && self.fun[6]>0.0 {for n in 1..=3 {let offset=(self.fun[6]*n as f32) as u32;if x>=offset {let q=base.get_pixel(x-offset,y);if q[3]>0 {p=image::Rgba([if n==1{255}else{40},if n==2{255}else{40},if n==3{255}else{40},q[3]/(n as u8+2)]);break;}}}}
                if p[3]==0 && self.fun[8]>0.0 {let r=self.fun[8] as u32; for (a,b) in [(x.saturating_sub(r),y),(x.saturating_add(r).min(w-1),y),(x,y.saturating_sub(r)),(x,y.saturating_add(r).min(h-1))] {if base.get_pixel(a,b)[3]>0 {p=image::Rgba([255,255,255,255]);break;}}}
                if self.fun[9]>0.0 && (!self.scoped || p[3]>0) {let hash=(x/12).wrapping_mul(374761393)^(y/12).wrapping_mul(668265263);if hash%1000<(self.fun[9]*4.0) as u32 && x%12==6 && (y+self.frame)%12==6 {p=image::Rgba([255,220,100,255]);}}
                out.put_pixel(x,y,p);
            }}
        }
    }
    fn extra_pixels(&self,img:&mut image::RgbaImage,fx:[f32;8]) {
        let base=img.clone();let (w,h)=img.dimensions();let t=self.frame as f32/self.fps.max(1) as f32;
        let at=(t*1000.0) as usize;let peak=self.waveform.get(at..at.saturating_add(40).min(self.waveform.len())).unwrap_or(&[]).iter().fold(0.0_f32,|a,b|a.max(b.abs()));
        for y in 0..h {for x in 0..w {
            let get=|dx:i32| *base.get_pixel((x as i32+dx).clamp(0,w as i32-1) as u32,y);
            let shift=(fx[0]+peak*fx[7]).round() as i32;let mut p=get(0);if p[3]==0{continue;}
            p[0]=get(shift)[0];p[2]=get(-shift)[2];
            let noise=((x.wrapping_mul(374761393)^y.wrapping_mul(668265263)^self.frame.wrapping_mul(2246822519))%251) as f32/250.0-0.5;
            for c in 0..3 {let mut v=p[c] as f32;if fx[1]>=2.0{v=(v/255.0*(fx[1]-1.0)).round()*255.0/(fx[1]-1.0);}v+=noise*fx[2];if y%4==0{v-=fx[3];}if x%6<2&&y%6<2{v-=fx[4];}v+=peak*fx[5];p[c]=v.clamp(0.0,255.0) as u8;}
            p[3]=(p[3] as f32*(1.0-fx[6])).round() as u8;img.put_pixel(x,y,p);
        }}
    }
    fn chaos_pixels(&self,out:&mut image::RgbaImage,fx:[f32;6]) {
        let (w,h)=out.dimensions();if w==0||h==0{return;}let base=out.clone();
        for y in 0..h {for x in 0..w {let shift=if (y/8+self.frame)%5==0{fx[1] as i32}else{0};let sx=(x as i32+shift).clamp(0,w as i32-1) as u32;let mut p=*base.get_pixel(sx,y);
        if p[3]==0 && fx[0]>0.0 {for i in 1..=3 {let d=(fx[0]*i as f32) as u32;if x>=d {let q=base.get_pixel(x-d,y);if q[3]>0 {p=image::Rgba([q[0],q[1],q[2],q[3]/(i as u8+1)]);break;}}}}
        if p[3]>0 {let levels=fx[2].round().max(2.0);for c in 0..3 {let mut v=p[c] as f32;if fx[2]>0.0 {v=(v/255.0*(levels-1.0)).round()/(levels-1.0)*255.0;}if fx[3]>0.0 && (x+y)%4==0 {v-=fx[3];}p[c]=v.clamp(0.0,255.0) as u8;}}out.put_pixel(x,y,p);
        }}
    }
    fn render_frame(&self)->Result<image::RgbaImage,String>{
        let mut e=self.studio_values(); e[9]=e[9].max(self.smear);
        let (w,h)=(self.size.x as u32,self.size.y as u32);
        if w==0 || h==0 || u64::from(w)*u64::from(h)>16_777_216 {return Err("Export supports up to 16 million pixels per frame".into());}
        let mut out=image::RgbaImage::new(w,h);
        for s in self.ordered_sprites() {
            let isolated=(self.lab.contains_key(&s.layer)||self.pins.contains_key(&s.layer)||self.chaos_layers.contains_key(&s.layer)) || (self.scoped && self.targets.contains(&s.layer)) || self.layer_fx.contains_key(&s.layer);
            let mut layer=image::RgbaImage::new(if isolated {w}else{0},if isolated {h}else{0});
            let target=if isolated {&mut layer}else{&mut out};
            let n=if (self.lab.contains_key(&s.layer)||self.pins.contains_key(&s.layer)||self.chaos_layers.contains_key(&s.layer))||self.mesh_strength>0.0||self.advanced[s.bone][0]!=0.0||self.advanced[s.bone][1]!=0.0 {16}else{1};
            let sw=(s.max.x-s.min.x) as usize;let sh=(s.max.y-s.min.y) as usize;
            let mut raster=image::RgbaImage::new(w,h);
            for gy in 0..n {for gx in 0..n {
                let uv=|x:usize,y:usize|pos2(x as f32/n as f32,y as f32/n as f32);
                let q=[uv(gx,gy),uv(gx+1,gy),uv(gx,gy+1),uv(gx+1,gy+1)];
                let p=q.map(|v|self.camera(self.warp(s,v.x,v.y),e));
                for [i,j,k] in [[0usize,1,2],[1,3,2]] {let a=p[i];let u=p[j]-a;let v=p[k]-a;let det=u.x*v.y-u.y*v.x;if det.abs()<1e-8{continue;}
                    let x0=a.x.min(p[j].x).min(p[k].x).floor().max(0.0) as u32;let x1=a.x.max(p[j].x).max(p[k].x).ceil().max(0.0) as u32;
                    let y0=a.y.min(p[j].y).min(p[k].y).floor().max(0.0) as u32;let y1=a.y.max(p[j].y).max(p[k].y).ceil().max(0.0) as u32;
                    for y in y0..y1.min(h){for x in x0..x1.min(w){let d=pos2(x as f32+0.5,y as f32+0.5)-a;let b=(d.x*v.y-d.y*v.x)/det;let c=(u.x*d.y-u.y*d.x)/det;if b<0.0||c<0.0||b+c>1.0{continue;}
                        let uv=q[i]+(q[j]-q[i])*b+(q[k]-q[i])*c;let ix=((uv.x*sw as f32) as usize).min(sw-1);let iy=((uv.y*sh as f32) as usize).min(sh-1);let src=&s.pixels[(iy*sw+ix)*4..(iy*sw+ix)*4+4];if src[3]==0{continue;}
                        let mut px=[0u8;4];for ch in 0..3{px[ch]=(src[ch] as f32*255.0/src[3] as f32).min(255.0) as u8;}px[3]=(src[3] as f32*s.opacity.clamp(0.0,1.0)) as u8;raster.put_pixel(x,y,image::Rgba(px));
                    }}
                }
            }}
            for (x,y,p) in raster.enumerate_pixels(){let sa=p[3] as f32/255.0;if sa==0.0{continue;}let d=target.get_pixel_mut(x,y);let da=d[3] as f32/255.0;let oa=sa+da*(1.0-sa);for c in 0..3{d[c]=((p[c] as f32*sa+d[c] as f32*da*(1.0-sa))/oa).round() as u8;}d[3]=(oa*255.0).round() as u8;}
            if isolated {
                if self.scoped && self.targets.contains(&s.layer) {self.funsies_pixels(&mut layer);}
                if let Some(fx)=self.layer_fx.get(&s.layer){self.extra_pixels(&mut layer,*fx);}
                if let Some(fx)=self.chaos_layers.get(&s.layer){for &node in &self.node_order {if node<4 {let mut one=[0.0;6];one[node]=fx[node];if one[node]>0.0{self.chaos_pixels(&mut layer,one);}}}}
                if let Some(l)=self.lab.get(&s.layer){for (x,y,p) in layer.enumerate_pixels_mut(){if p[3]==0{continue;}if l.mask>0.0 {p[3]=(p[3] as f32*(1.0-l.mask*(y as f32/h as f32))).round() as u8;}p[0]=(p[0] as f32+l.tint).clamp(0.0,255.0) as u8;if l.particles>0.0 && (x.wrapping_mul(73856093)^y.wrapping_mul(19349663)^self.frame.wrapping_mul(83492791))%10000 < l.particles as u32 {p[0]=255;p[1]=255;p[2]=180;}}}

                for (x,y,p) in layer.enumerate_pixels(){let sa=p[3] as f32/255.0;if sa==0.0{continue;}let d=out.get_pixel_mut(x,y);let da=d[3] as f32/255.0;let oa=sa+da*(1.0-sa);for c in 0..3{d[c]=((p[c] as f32*sa+d[c] as f32*da*(1.0-sa))/oa).round() as u8;}d[3]=(oa*255.0).round() as u8;}
            }
        }
        if e[4]!=1.0 || e[5..].iter().any(|v|v.abs()>0.001) {
            let base=out.clone(); let frame=self.frame;
            for y in 0..h {for x in 0..w {
                let hash=x.wrapping_mul(374761393)^y.wrapping_mul(668265263)^frame.wrapping_mul(2246822519);
                let shift=((y as f32*0.13+frame as f32*0.7).sin()*e[7]+if (y/12+frame)%7==0 {e[6]}else{0.0}).round() as i32;
                let get=|dx:i32| *base.get_pixel((x as i32+shift+dx).clamp(0,w as i32-1) as u32,y);
                let mut p=get(0);let ca=e[5].round() as i32;let r=get(ca);let b=get(-ca);p[0]=r[0];p[2]=b[2];p[3]=p[3].max(r[3]).max(b[3]);
                let ghost=get(-(e[9].round() as i32));if e[9]>0.0 && ghost[3]>0 {for c in 0..3 {p[c]=(p[c] as f32*0.8+ghost[c] as f32*0.2) as u8;}p[3]=p[3].max(ghost[3]/4);}
                let grain=((hash%251) as f32/250.0-0.5)*e[8];let dot=if (x%6<2)&&(y%6<2){e[11]}else{0.0};for c in 0..3 {p[c]=(p[c] as f32+grain-dot).clamp(0.0,255.0) as u8;}p[3]=(p[3] as f32*e[4].clamp(0.0,1.0)) as u8;out.put_pixel(x,y,p);
            }}
        }
        if !self.scoped { self.funsies_pixels(&mut out); }
        if self.gradient>0.0 || self.glow>0.0 {let at=(self.frame as f32/self.fps as f32*1000.0) as usize;let peak=self.waveform.get(at..(at+40).min(self.waveform.len())).unwrap_or(&[]).iter().fold(0.0_f32,|a,b|a.max(b.abs()));for p in out.pixels_mut(){if p[3]==0{continue;}let l=(p[0] as f32*0.299+p[1] as f32*0.587+p[2] as f32*0.114)/255.0;let phase=self.frame as f32*0.08;for c in 0..3 {let mapped=255.0*l*(0.55+0.45*(phase+c as f32*2.094).sin());p[c]=(p[c] as f32*(1.0-self.gradient)+mapped*self.gradient+peak*self.glow*100.0).clamp(0.0,255.0) as u8;}}}
        Ok(out)
    }
    fn export(&mut self,gif:bool)->Result<(),String>{
        let path=if gif {rfd::FileDialog::new().add_filter("GIF",&["gif"]).set_file_name("animation.gif").save_file()} else {rfd::FileDialog::new().pick_folder()};
        let Some(path)=path else{return Ok(());};
        self.export_to(path,gif)
    }
    fn export_to(&mut self,path:std::path::PathBuf,gif:bool)->Result<(),String>{
        self.playing=false;self.stop_audio();let old=self.frame;let pose=self.angles.clone();
        let result=(||->Result<(),String>{
            if gif {let file=std::fs::File::create(&path).map_err(|e|e.to_string())?;let mut enc=image::codecs::gif::GifEncoder::new_with_speed(file,1);if self.looping {enc.set_repeat(image::codecs::gif::Repeat::Infinite).map_err(|e|e.to_string())?;}
                for f in 0..self.length {self.frame=f;self.sample();let img=self.render_frame()?;if f==0 && img.pixels().all(|p|p[3]==0){return Err("First rendered frame is transparent; check bound layers and camera".into());}enc.encode_frame(image::Frame::from_parts(img,0,0,image::Delay::from_numer_denom_ms(1000,self.fps))).map_err(|e|e.to_string())?;}
            } else {for f in 0..self.length {self.frame=f;self.sample();self.render_frame()?.save(path.join(format!("rig-frame-{f:04}.png"))).map_err(|e|e.to_string())?;}}
            Ok(())})();self.frame=old;self.angles=pose;result
    }
    fn map(&self,p:Pos2,i:usize)->Pos2 { self.map_scoped(p,i,!self.scoped || self.sprites.iter().any(|s|s.bone==i && self.targets.contains(&s.layer))) }
    fn map_scoped(&self, mut p:Pos2, mut i:usize, enabled:bool)->Pos2 {
        loop {let b=&self.bones[i];let fun=if enabled{self.fun}else{[0.0;10]};let k=i*5; let d=p-b.joint; let pulse=(self.frame as f32/self.fps as f32*self.bpm/60.0*std::f32::consts::TAU+self.beat_offset*std::f32::consts::TAU).sin(); let ex=self.extras[i];let t=self.frame as f32/self.fps as f32;let adv=self.advanced[i];let wind=adv[2]*(t*adv[3].max(0.1)*6.283185-i as f32*adv[4]).sin();let follow=if let Some(parent)=b.parent {let lag=(adv[5]*self.fps as f32).round() as u32;let old=self.keys.range(..=self.frame.saturating_sub(lag)).next_back().map(|(_,v)|v[parent*5]).unwrap_or(self.angles[parent*5]);(old-self.angles[parent*5])*adv[6]}else{0.0};let breathing=ex[0]*(t*2.0).sin();let blink=if ex[1]>0.0 {1.0-ex[1]*(1.0-((t%3.0)-1.5).abs()*12.0).max(0.0)}else{1.0};let squash=(1.0+fun[0]*pulse*ex[3]+breathing).max(0.1); p=b.joint+vec2(d.x*(1.0+self.angles[k+3]).max(0.05)*squash,d.y*(1.0+self.angles[k+4]).max(0.05)/squash*blink.max(0.05)); let wobble=(self.spring+fun[1])*ex[3]*(t*12.0-i as f32*0.5-ex[2]).sin(); p=rotated(p,b.joint,(self.angles[k]+wobble+wind+follow+fun[3]*(self.frame as f32*1.71+i as f32*3.1).sin()).to_radians())+vec2(self.angles[k+1],self.angles[k+2]-if b.parent.is_none(){fun[2]*pulse.abs()}else{0.0});match b.parent {Some(parent) if parent<i=>i=parent,_=>break,}}
        p
    }
    // CCD in document space; adjusts ancestors and respects local angle limits.
    fn solve_ik(&mut self, target: Pos2) {
        let end=self.track; let mut chain=vec![end]; let mut j=end;
        while let Some(p)=self.bones[j].parent {if p>=j {break;} chain.push(p);j=p;}
        for _ in 0..16 {for &i in &chain {
            let pivot=self.map(self.bones[i].joint,i);let a=self.map(self.bones[end].tip,end)-pivot;let b=target-pivot;
            if a.length_sq()<0.0001 || b.length_sq()<0.0001 {continue;}
            let delta=(a.x*b.y-a.y*b.x).atan2(a.dot(b)).to_degrees();
            self.angles[i*5]=(self.angles[i*5]+delta).clamp(self.limits[i][0],self.limits[i][1]);
        } if (self.map(self.bones[end].tip,end)-target).length_sq()<0.25 {break;} }
    }
    fn read_waveform(&mut self) {
        self.waveform.clear(); let Some(path)=&self.audio else{return;};
        let result=std::process::Command::new("ffmpeg").args(["-v","error","-i"]).arg(path).args(["-t","600","-ac","1","-ar","1000","-f","s16le","-"]).output();
        match result {Ok(o) if o.status.success()=>{self.waveform=o.stdout.chunks_exact(2).map(|b|i16::from_le_bytes([b[0],b[1]]) as f32/32768.0).collect();},_=>self.status="Waveform requires FFmpeg".into()}
    }
    fn deform(&self,p:Pos2,i:usize)->Pos2 {
        let a=self.map(p,i);let Some(parent)=self.bones[i].parent else{return a;};
        let bone=&self.bones[i];let radius=(bone.tip-bone.joint).length().max(1.0)*0.65;
        let t=(1.0-(p-bone.joint).length()/radius).clamp(0.0,1.0);let w=self.mesh_strength*t*t*(3.0-2.0*t);
        a+(self.map(p,parent)-a)*w
    }
    fn warp(&self,s:&Sprite,u:f32,v:f32)->Pos2 {
        let a=self.advanced[s.bone]; let x=u-0.5; let y=v-0.5;
        let p=pos2(s.min.x+(s.max.x-s.min.x)*(0.5+x*(1.0+a[1]*y)+a[0]*y*y),s.min.y+(s.max.y-s.min.y)*v);
        let enabled=!self.scoped||self.targets.contains(&s.layer);
        let mut mapped=self.map_scoped(p,s.bone,enabled);
        if let Some(parent)=self.bones[s.bone].parent {let bone=&self.bones[s.bone];let radius=(bone.tip-bone.joint).length().max(1.0)*0.65;let t=(1.0-(p-bone.joint).length()/radius).clamp(0.0,1.0);let delta=self.map_scoped(p,parent,enabled)-mapped;mapped+=delta*(self.mesh_strength*t*t*(3.0-2.0*t));}
        let mut p=mapped;
        if let Some(pins)=self.pins.get(&s.layer){for pin in pins {let d=(u-pin[0]).powi(2)+(v-pin[1]).powi(2);p+=vec2(pin[2],pin[3])*(-12.0*d).exp();}}
        if let Some(fx)=self.chaos_layers.get(&s.layer){p+=vec2((v*12.0+self.frame as f32*0.3).sin()*fx[4],(u*8.0+self.frame as f32*0.2).sin()*fx[5]*v*v);}

        if let Some(l)=self.lab.get(&s.layer){let d=(u-l.pin[0]).powi(2)+(v-l.pin[1]).powi(2);let weight=(-d*12.0).exp();p+=vec2(l.pin[2],l.pin[3])*weight;let e=self.studio_values();p+=vec2(e[0],e[1])*l.depth;}
        p
    }
    fn ordered_sprites(&self)->Vec<&Sprite>{
        let mut sprites:Vec<_>=self.sprites.iter().enumerate().filter(|(_,s)| !self.lab.get(&s.layer).map(|l|l.hidden).unwrap_or(false) && !self.hidden_keys.range((s.bone,0)..=(s.bone,self.frame)).next_back().map(|(_,v)|*v).unwrap_or(false)).collect();
        sprites.sort_by_key(|(i,s)|(self.order_keys.range((s.bone,0)..=(s.bone,self.frame)).next_back().map(|(_,v)|*v).unwrap_or(0),*i));
        sprites.into_iter().map(|(_,s)|s).collect()
    }
    fn sprite_mesh(&self,s:&Sprite,screen:impl Fn(Pos2)->Pos2,alpha:f32)->egui::Mesh {
        let mut mesh=egui::Mesh::with_texture(s.texture.id());let n=if (self.lab.contains_key(&s.layer)||self.pins.contains_key(&s.layer)||self.chaos_layers.contains_key(&s.layer)) || self.mesh_strength>0.0 || self.advanced[s.bone][0]!=0.0 || self.advanced[s.bone][1]!=0.0 {16u32}else{1};
        for y in 0..=n {for x in 0..=n {let u=x as f32/n as f32;let v=y as f32/n as f32;let p=pos2(s.min.x+(s.max.x-s.min.x)*u,s.min.y+(s.max.y-s.min.y)*v);mesh.vertices.push(egui::epaint::Vertex{pos:screen(self.warp(s,u,v)),uv:pos2(u,v),color:Color32::WHITE.gamma_multiply(alpha*s.opacity.clamp(0.0,1.0))});}}
        for y in 0..n {for x in 0..n {let a=y*(n+1)+x;let b=a+1;let c=a+n+1;mesh.indices.extend_from_slice(&[a,b,c,b,c+1,c]);}}mesh
    }
    fn preset(&mut self,shake:bool){let base=self.angles.clone();for j in 0..=4 {let f=(self.length-1)*j/4;let mut p=base.clone();if j%2==1 {for i in 0..self.bones.len(){if shake {p[i*5]+=if j==1 {12.0}else{-12.0};}else if self.bones[i].parent.is_none(){p[i*5+2]-=20.0;p[i*5+3]-=0.1;p[i*5+4]+=0.1;}}}self.keys.insert(f,p);}self.sample();}
    fn stop_audio(&mut self){if let Some(mut c)=self.audio_player.take(){let _=c.kill();let _=c.wait();}}
    fn start_audio(&mut self){if let Some(p)=&self.audio {match std::process::Command::new("ffplay").args(["-nodisp","-autoexit","-loglevel","error","-ss",&format!("{}",self.frame as f64/self.fps as f64)]).arg(p).spawn(){Ok(c)=>self.audio_player=Some(c),Err(e)=>self.status=format!("Audio: {e}")}}}
    fn save_motion(&self)->Result<String,String>{let Some(p)=rfd::FileDialog::new().set_file_name("motion.rig").save_file() else{return Ok("Cancelled".into());};let t=self.motion_text();std::fs::write(p,t).map_err(|e|e.to_string())?;Ok("Motion saved".into())}
    fn motion_text(&self)->String{let mut t=format!("RIG4 {} {} {} {} {} {} {} {} {} {}\n",self.bones.len(),self.length,self.fps,self.easing,self.curve[0],self.curve[1],self.spring,self.damping,self.curve_x[0],self.curve_x[1]);for (f,v) in &self.keys {t+=&format!("{} {}\n",f,v.iter().map(|x|x.to_string()).collect::<Vec<_>>().join(" "));}for (k,track) in &self.tracks{for (f,v) in track{t+=&format!("T {k} {f} {v}\n");}}for ((k,f),c) in &self.segment_curves{t+=&format!("C {k} {f} {}\n",c.iter().map(|x|x.to_string()).collect::<Vec<_>>().join(" "));}t+=&format!("G {} {} {} {}\n",self.frequency,self.amplitude,self.phase,self.steps);t}
    fn load_motion(&mut self)->Result<String,String>{let Some(p)=rfd::FileDialog::new().pick_file() else{return Ok("Cancelled".into());};let t=std::fs::read_to_string(p).map_err(|e|e.to_string())?;self.parse_motion(&t) }
    fn parse_motion(&mut self,t:&str)->Result<String,String>{let mut lines=t.lines();let h:Vec<_>=lines.next().unwrap_or("").split_whitespace().collect();if !((h.len()==9&&h[0]=="RIG3")||(h.len()==11&&h[0]=="RIG4"))||h[1].parse::<usize>().ok()!=Some(self.bones.len()){return Err("Motion requires the same bone count and order".into());}let len=h[2].parse::<u32>().map_err(|e|e.to_string())?;let fps=h[3].parse::<u32>().map_err(|e|e.to_string())?;let ease=h[4].parse::<usize>().map_err(|e|e.to_string())?;if !(2..=600).contains(&len)||!(1..=60).contains(&fps)||ease>12{return Err("Invalid motion header".into());}let settings=h[5..].iter().map(|x|x.parse::<f32>()).collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;if settings.iter().any(|x|!x.is_finite()){return Err("Invalid settings".into());}let mut keys=std::collections::BTreeMap::new();let mut tracks:std::collections::BTreeMap<usize,std::collections::BTreeMap<u32,f32>>=Default::default();let mut curves=std::collections::BTreeMap::new();let mut global=[4.0_f32,0.5,0.0,5.0];for line in lines {let parts:Vec<_>=line.split_whitespace().collect();if matches!(parts.first().copied(),Some("T"|"C"|"G")){let v=parts[1..].iter().map(|x|x.parse::<f32>()).collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;if v.iter().any(|x|!x.is_finite()){return Err("Invalid track data".into());}if parts[0]=="G" && v.len()==4{global.copy_from_slice(&v);continue;}if v.len()<2||v[0]<0.0||v[0]>= (self.bones.len()*5) as f32||v[1]<0.0||v[1]>=len as f32{return Err("Invalid track index".into());}let(k,f)=(v[0] as usize,v[1] as u32);if parts[0]=="T"&&v.len()==3{tracks.entry(k).or_default().insert(f,v[2]);}else if parts[0]=="C"&&v.len()==11{let mut c=[0.0;9];c.copy_from_slice(&v[2..]);curves.insert((k,f),c);}else{return Err("Invalid track row".into());}continue;}let mut w=line.split_whitespace();let f=w.next().unwrap_or("").parse::<u32>().map_err(|e|e.to_string())?;let v=w.map(|x|x.parse::<f32>()).collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;if f>=len||v.len()!=self.bones.len()*5||v.iter().any(|x|!x.is_finite()){return Err("Invalid keyframe".into());}keys.insert(f,v);}self.stop_audio();self.playing=false;self.length=len;self.fps=fps;self.easing=ease;self.curve=[settings[0],settings[1]];self.curve_x=if settings.len()==6{[settings[4].clamp(0.0,1.0),settings[5].clamp(0.0,1.0)]}else{[0.33333334,0.6666667]};self.spring=settings[2];self.damping=settings[3];self.keys=keys;self.tracks=tracks;self.segment_curves=curves;self.frequency=global[0].clamp(1.0,20.0);self.amplitude=global[1].clamp(0.0,2.0);self.phase=global[2];self.steps=(global[3] as u32).clamp(1,32);self.frame=0;self.sample();Ok("Motion loaded".into())}
    fn video_export(&mut self,mp4:bool)->Result<String,String>{self.playing=false;self.stop_audio();let ext=if mp4{"mp4"}else{"webp"};let Some(path)=rfd::FileDialog::new().add_filter(ext,&[ext]).set_file_name(format!("animation.{ext}")).save_file() else{return Ok("Cancelled".into());};let dir=std::env::temp_dir().join(format!("rigcraft-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos()));std::fs::create_dir(&dir).map_err(|e|e.to_string())?;let old=self.frame;let pose=self.angles.clone();let result=(||->Result<String,String>{for f in 0..self.length{self.frame=f;self.sample();self.render_frame()?.save(dir.join(format!("frame-{f:04}.png"))).map_err(|e|e.to_string())?;}let mut cmd=std::process::Command::new("ffmpeg");cmd.args(["-y","-framerate",&self.fps.to_string(),"-i"]).arg(dir.join("frame-%04d.png"));if mp4 {if let Some(a)=&self.audio{cmd.arg("-i").arg(a).args(["-c:a","aac"]);}cmd.args(["-c:v","libx264","-vf","pad=ceil(iw/2)*2:ceil(ih/2)*2","-pix_fmt","yuv420p"]);}else{cmd.args(["-c:v","libwebp_anim","-loop",if self.looping{"0"}else{"1"}]);}let out=cmd.args(["-t",&format!("{}",self.length as f64/self.fps as f64)]).arg(path).output().map_err(|e|format!("FFmpeg required: {e}"))?;if !out.status.success(){return Err(String::from_utf8_lossy(&out.stderr).into_owned());}Ok("Export complete".into())})();self.frame=old;self.angles=pose;let _=std::fs::remove_dir_all(dir);result}
    fn project_text(&self)->String {
        let mut t=self.motion_text();t.push_str("PROJECT2\n");
        for (id,fx) in &self.chaos_layers {t+=&format!("E {id} {}\n",fx.iter().map(|x|x.to_string()).collect::<Vec<_>>().join(" "));}
        for (id,fx) in &self.layer_fx {t+=&format!("L {id} {}\n",fx.iter().map(|x|x.to_string()).collect::<Vec<_>>().join(" "));}
        for (id,pins) in &self.pins {for pin in pins {t+=&format!("P {id} {}\n",pin.iter().map(|x|x.to_string()).collect::<Vec<_>>().join(" "));}}
        t+=&format!("N {}\n",self.node_order.iter().map(|x|x.to_string()).collect::<Vec<_>>().join(" "));t
    }
    fn parse_project(&mut self,t:&str)->Result<String,String>{
        let (motion,extra)=t.split_once("PROJECT2\n").ok_or("Missing project marker")?;
        let mut chaos=std::collections::BTreeMap::new();let mut layers=std::collections::BTreeMap::new();let mut pins:std::collections::BTreeMap<u64,Vec<[f32;4]>>=Default::default();let mut order:Vec<usize>=(0..6).collect();
        for line in extra.lines(){let mut w=line.split_whitespace();let kind=w.next().ok_or("Empty row")?;if kind=="N"{order=w.map(str::parse::<usize>).collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;let mut sorted=order.clone();sorted.sort_unstable();if sorted!=vec![0,1,2,3,4,5]{return Err("Invalid graph order".into());}continue;}
        let id=w.next().ok_or("Missing layer")?.parse::<u64>().map_err(|e|e.to_string())?;if !self.sprites.iter().any(|s|s.layer==id){return Err("Project requires original layer IDs".into());}let v=w.map(str::parse::<f32>).collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;if v.iter().any(|x|!x.is_finite()||x.abs()>10000.0){return Err("Invalid effect value".into());}match kind{"E"=>{chaos.insert(id,<[f32;6]>::try_from(v).map_err(|_|"Invalid Chaos row")?);},"L"=>{layers.insert(id,<[f32;8]>::try_from(v).map_err(|_|"Invalid layer row")?);},"P"=>{let p=pins.entry(id).or_default();if p.len()>=16{return Err("Too many pins".into());}p.push(<[f32;4]>::try_from(v).map_err(|_|"Invalid pin row")?);},_=>return Err("Unknown project row".into())}}
        self.parse_motion(motion)?;self.chaos_layers=chaos;self.layer_fx=layers;self.pins=pins;self.node_order=order;Ok("Project sidecar loaded".into())
    }
    fn show(&mut self,ctx:&egui::Context)->bool {
        let now=ctx.input(|i|i.time);
        if now-self.recovery_at>=60.0 {self.recovery_at=now;if let Some(p)=&self.recovery {if let Err(e)=std::fs::write(p,self.motion_text()){self.status=format!("Recovery write failed: {e}");}}}

        if self.playing {
            let elapsed=((now-self.clock).max(0.0)*self.fps as f64) as u32;
            let next=self.start_frame.saturating_add(elapsed);
            if self.looping {let f=if self.pingpong {let period=2*(self.length-1);let q=next%period;q.min(period-q)}else{next%self.length};if f<self.frame && !self.continuous_audio {self.stop_audio();self.frame=f;self.start_audio();}self.frame=f;} else {self.frame=next.min(self.length-1);if next>=self.length {self.playing=false;self.stop_audio();}}
            self.sample();ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        let mut open=true;
        let screen = ctx.content_rect();
        let usable = vec2((screen.width()-32.0).max(160.0), (screen.height()-64.0).max(120.0));
        let expanded = self.expanded;
        let mut window = egui::Window::new("Rig Animation — preview")
            .open(&mut open).resizable(!expanded).collapsible(false)
            .default_width(760.0_f32.min(usable.x)).default_height(650.0_f32.min(usable.y))
            .min_size(vec2(160.0,120.0)).max_size(usable);
        if expanded { window = window.fixed_pos(screen.min + vec2(12.0,12.0)).fixed_size(usable); }
        window.show(ctx,|ui|{
            if self.stripe && self.stripe_minutes > 0 {
                let elapsed = self.stripe_last_reminder.get_or_insert_with(std::time::Instant::now).elapsed();
                let interval = std::time::Duration::from_secs(self.stripe_minutes * 60);
                if elapsed >= interval {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(Color32::LIGHT_RED, "Stripe: SQUEAK! Time to save your motion!");
                        if ui.button("Save motion now").clicked() {
                            match self.save_motion() {
                                Ok(msg) => { if msg == "Motion saved" { self.stripe_last_reminder = Some(std::time::Instant::now()); } self.status = msg; }
                                Err(e) => self.status = e,
                            }
                        }
                        if ui.button(format!("Remind me in {} min", self.stripe_minutes)).clicked() { self.stripe_last_reminder = Some(std::time::Instant::now()); }
                    });
                } else { ctx.request_repaint_after(interval.saturating_sub(elapsed)); }
            } else { self.stripe_last_reminder = None; }
            ui.horizontal_wrapped(|ui| {
                if ui.button(if expanded { "Restore window" } else { "Maximize window" }).clicked() { self.expanded = !expanded; }
                ui.checkbox(&mut self.preview_only,"Preview only"); ui.label("Drag window edges to resize");
            });
            let workspace_height = ui.available_height().min(usable.y).max(80.0);
            let preview_height = if self.preview_only {(workspace_height-50.0).max(40.0)}else{(workspace_height * 0.38).clamp(40.0,360.0)};

            let width=ui.available_width().max(100.0);let (r,preview_response)=ui.allocate_exact_size(vec2(width,preview_height),egui::Sense::click_and_drag());
            let painter=ui.painter().with_clip_rect(r);painter.rect_filled(r,0.0,Color32::from_gray(45));
            let scale=(r.width()/self.size.x).min(r.height()/self.size.y);let origin=r.center()-self.size*scale*0.5;
            let screen=|p:Pos2|origin+p.to_vec2()*scale;
            if !self.playing && (preview_response.dragged() || (self.mouse_follow && preview_response.hovered())){if let Some(p)=preview_response.hover_pos().or_else(||preview_response.interact_pointer_pos()){
                let target=pos2((p.x-origin.x)/scale,(p.y-origin.y)/scale);
                if self.ik {self.solve_ik(target);} else if let Some(b)=self.bones.get(self.track){
                    let a=self.map(b.joint,self.track);let z=self.map(b.tip,self.track);let u=z-a;let v=target-a;
                    if u.length_sq()>0.01 && v.length_sq()>0.01 {let delta=v.y.atan2(v.x)-u.y.atan2(u.x);let k=self.track*5;self.angles[k]=(self.angles[k]+delta.sin().atan2(delta.cos()).to_degrees()).clamp(-360.0,360.0);}
                }
            }}
            if self.recording && !self.playing && preview_response.dragged(){self.keys.insert(self.frame,self.angles.clone());}
            let studio_active=!self.chaos_layers.is_empty() || !self.pins.is_empty() || !self.lab.is_empty() || self.mesh_strength>0.0 || self.advanced.iter().any(|a|a[0]!=0.0||a[1]!=0.0) || !self.layer_fx.is_empty() || self.gradient>0.0 || self.glow>0.0 || self.smear>0.0 || self.fun[4..].iter().any(|v|*v>0.0) || !self.studio_keys.is_empty() || self.studio != [0.,0.,1.,0.,1.,0.,0.,0.,0.,0.,0.,0.];
            if !self.draft_preview && studio_active {
                if let Ok(img)=self.render_frame(){let color=egui::ColorImage::from_rgba_unmultiplied([img.width() as usize,img.height() as usize],img.as_raw());if let Some(tex)=&mut self.studio_preview{tex.set(color,egui::TextureOptions::LINEAR);}else{self.studio_preview=Some(ctx.load_texture("studio composite",color,egui::TextureOptions::LINEAR));}if let Some(tex)=&self.studio_preview{painter.image(tex.id(),Rect::from_min_size(origin,self.size*scale),Rect::from_min_max(pos2(0.,0.),pos2(1.,1.)),Color32::WHITE);}}
            } else {
            if self.onion && self.frame>0 {let old=self.frame;let pose=self.angles.clone();self.frame-=1;self.sample();for s in self.ordered_sprites() {painter.add(egui::Shape::mesh(self.sprite_mesh(s,&screen,0.25)));}self.frame=old;self.angles=pose;}
            for s in self.ordered_sprites() {painter.add(egui::Shape::mesh(self.sprite_mesh(s,&screen,1.0)));}
            }
            if self.skeleton && !studio_active {for (i,b) in self.bones.iter().enumerate(){let a=screen(self.map(b.joint,i));let z=screen(self.map(b.tip,i));let c=if i==self.track{Color32::YELLOW}else{Color32::LIGHT_GREEN};painter.line_segment([a,z],egui::Stroke::new(2.0,c));painter.circle_filled(a,3.0,c);painter.circle_stroke(z,4.0,egui::Stroke::new(1.0,c));}}
            if self.path_view {let k=self.track*5;let points:Vec<_>=self.keys.values().map(|v|screen(self.bones[self.track].joint+vec2(v[k+1],v[k+2]))).collect();for pair in points.windows(2){painter.line_segment([pair[0],pair[1]],egui::Stroke::new(2.0,Color32::LIGHT_BLUE));}}
            if self.preview_only{return;}
            ui.separator();
            egui::ScrollArea::vertical().id_salt("rig_workspace_controls").max_height((workspace_height-preview_height-24.0).max(40.0)).auto_shrink([false,false]).show(ui, |ui| {
            ui.label("RigCraft v0.12 CHAOS ENGINE — original artwork is untouched. Export includes bound layers only.");
            ui.horizontal_wrapped(|ui|{if ui.add_enabled(!self.playing,egui::Button::new("Export GIF")).clicked(){self.status=match self.export(true){Ok(())=>"Export finished or cancelled".into(),Err(e)=>e};}if ui.add_enabled(!self.playing,egui::Button::new("Export PNG sequence")).clicked(){self.status=match self.export(false){Ok(())=>"Export finished or cancelled".into(),Err(e)=>e};}});
            ui.label(&self.status);
            ui.collapsing("Animator tools v0.9",|ui|{
                ui.checkbox(&mut self.mouse_follow,"Mouse follow selected bone");ui.checkbox(&mut self.path_view,"Show local translation path");
                let ex=&mut self.extras[self.track];for (i,(name,max)) in [("Breathing",0.4),("Automatic blink (select eyes)",1.0),("Follow-through phase",6.28),("Bone effect multiplier",2.0)].into_iter().enumerate(){ui.add(egui::Slider::new(&mut ex[i],0.0..=max).text(name));}
                ui.add(egui::Slider::new(&mut self.gradient,0.0..=1.0).text("Animated gradient tint"));ui.add(egui::Slider::new(&mut self.glow,0.0..=2.0).text("Audio-reactive brightness"));ui.add(egui::Slider::new(&mut self.smear,0.0..=60.0).text("Ghost smear offset"));
                ui.add(egui::Slider::new(&mut self.zoom_t,1.0..=8.0).text("Timeline zoom"));
                ui.label("Ctrl-click pose keys to select; drag a selected key to move selection.");
                egui::ScrollArea::horizontal().id_salt("pose_zoom9").show(ui,|ui|{let (r,response)=ui.allocate_exact_size(vec2(400.0*self.zoom_t,48.0),egui::Sense::click_and_drag());let last_frame=self.length.saturating_sub(1);let x=|f:u32|r.left()+f as f32/last_frame.max(1) as f32*r.width();let frame_at=|p:Pos2|(((p.x-r.left())/r.width()).clamp(0.0,1.0)*last_frame as f32).round() as u32;let painter=ui.painter();painter.rect_filled(r,2.0,Color32::DARK_GRAY);for &f in self.keys.keys(){painter.circle_filled(pos2(x(f),r.center().y),5.0,if self.selected_keys.contains(&f){Color32::YELLOW}else{Color32::LIGHT_GREEN});}if !self.playing && (response.clicked()||response.drag_started()){if let Some(p)=response.interact_pointer_pos(){let f=frame_at(p);if let Some(key)=self.keys.keys().copied().min_by_key(|k|k.abs_diff(f)).filter(|k|(x(*k)-p.x).abs()<12.0){if ui.input(|i|i.modifiers.ctrl)&&response.clicked(){if !self.selected_keys.insert(key){self.selected_keys.remove(&key);}}else{if !self.selected_keys.contains(&key){self.selected_keys.clear();self.selected_keys.insert(key);}self.key_drag=Some(key);}self.frame=key;self.sample();}}}if response.drag_stopped(){if let (Some(start),Some(p))=(self.key_drag.take(),response.interact_pointer_pos()){let delta=frame_at(p) as i64-start as i64;let moves:Vec<_>=self.selected_keys.iter().map(|&f|(f,f as i64+delta)).collect();if moves.iter().all(|&(_,n)|n>=0&&n<self.length as i64&&(!self.keys.contains_key(&(n as u32))||self.selected_keys.contains(&(n as u32)))){let values:Vec<_>=moves.iter().filter_map(|&(f,n)|self.keys.remove(&f).map(|v|(n as u32,v))).collect();self.selected_keys.clear();for (f,v) in values{self.keys.insert(f,v);self.selected_keys.insert(f);}self.frame=frame_at(p);self.sample();}}}});
            });
            ui.collapsing("Advanced deformation & motion v0.10",|ui|{
                ui.label(format!("Selected: {}",self.bones[self.track].name));
                let a=&mut self.advanced[self.track];
                for (i,(label,min,max)) in [("Mesh bend (preview)",-1.0,1.0),("Perspective taper (preview)",-1.5,1.5),("Wind angle",0.0,45.0),("Wind Hz",0.1,8.0),("Chain phase",0.0,6.28),("Follow delay seconds",0.0,1.0),("Follow strength",0.0,1.0)].into_iter().enumerate(){ui.add(egui::Slider::new(&mut a[i],min..=max).text(label));}
                if ui.button("Reset selected deformation").clicked(){*a=[0.0;8];}
                ui.add(egui::Slider::new(&mut self.beat_offset,-1.0..=1.0).text("Beat phase (beats)"));
                let mut order=self.order_keys.range((self.track,0)..=(self.track,self.frame)).next_back().map(|(_,v)|*v).unwrap_or(0);
                if ui.add(egui::Slider::new(&mut order,-100..=100).text("Draw order key")).changed(){self.order_keys.insert((self.track,self.frame),order);}
                let mut hidden=self.hidden_keys.range((self.track,0)..=(self.track,self.frame)).next_back().map(|(_,v)|*v).unwrap_or(false);
                if ui.checkbox(&mut hidden,"Hide attachment at frame").changed(){self.hidden_keys.insert((self.track,self.frame),hidden);}
                if ui.button("Clear selected order / visibility keys").clicked(){self.order_keys.retain(|(i,_),_|*i!=self.track);self.hidden_keys.retain(|(i,_),_|*i!=self.track);}
                if ui.button("Match final pose to first").clicked(){if let Some(v)=self.keys.get(&0).cloned(){self.keys.insert(self.length-1,v);}for t in self.tracks.values_mut(){if let Some(v)=t.get(&0).copied(){t.insert(self.length-1,v);}}self.sample();}
                if ui.button("Add beat marker here").clicked(){if !self.beats.contains(&self.frame){self.beats.push(self.frame);self.beats.sort_unstable();}}
                if ui.button("Remove beat marker here").clicked(){self.beats.retain(|f|*f!=self.frame);}
                if ui.button("Audition audio from playhead").clicked(){self.stop_audio();self.start_audio();}
                if ui.button("Stop audio audition").clicked(){self.stop_audio();}
                ui.label("New controls are session-only. Bend/taper preview does not export yet.");
            });
            ui.collapsing("Layer Effects v0.11", |ui| {
                ui.checkbox(&mut self.scoped,"Target selected layers (off = entire composition)");
                ui.horizontal(|ui|{if ui.button("Select all").clicked(){self.targets=self.sprites.iter().map(|s|s.layer).collect();}if ui.button("Clear selection").clicked(){self.targets.clear();}});
                for s in &self.sprites {let mut selected=self.targets.contains(&s.layer);if ui.checkbox(&mut selected,&s.name).changed(){if selected{self.targets.insert(s.layer);}else{self.targets.remove(&s.layer);}}}
                for (i,(name,max)) in [("RGB split",32.0),("Posterize levels",32.0),("Grain",100.0),("Scanlines",100.0),("Halftone",100.0),("Audio brightness",150.0),("Transparency",1.0),("Audio RGB split",40.0)].into_iter().enumerate(){ui.add(egui::Slider::new(&mut self.edit_fx[i],0.0..=max).text(name));}
                if ui.button("Apply stack to targets").clicked(){for s in &self.sprites{if !self.scoped||self.targets.contains(&s.layer){self.layer_fx.insert(s.layer,self.edit_fx);}}}
                if ui.button("Remove stacks from targets").clicked(){for s in &self.sprites{if !self.scoped||self.targets.contains(&s.layer){self.layer_fx.remove(&s.layer);}}}
                ui.checkbox(&mut self.draft_preview,"Fast geometry preview (skips pixel effects)");
                ui.label("Layer stacks are session-only. Motion Funsies follow bone hierarchy. Studio camera and global grading remain composition-wide.");
            });
            ui.collapsing("Experimental Studio v0.11",|ui|{
                ui.label("Uses Layer Effects selection; scope off applies to every captured layer.");
                for (i,label) in ["Pin U","Pin V","Pin X offset","Pin Y offset"].iter().enumerate(){let range=if i<2{0.0..=1.0}else{-150.0..=150.0};ui.add(egui::Slider::new(&mut self.lab_edit.pin[i],range).text(*label));}
                ui.add(egui::Slider::new(&mut self.lab_edit.depth,-1.0..=2.0).text("Parallax depth"));
                ui.add(egui::Slider::new(&mut self.lab_edit.particles,0.0..=200.0).text("Sparkle density"));
                ui.add(egui::Slider::new(&mut self.lab_edit.mask,0.0..=1.0).text("Vertical fade mask"));
                ui.add(egui::Slider::new(&mut self.lab_edit.tint,-100.0..=100.0).text("Red grading"));
                ui.checkbox(&mut self.lab_edit.hidden,"Hide target (expression variant)");
                if ui.button("Apply experimental settings").clicked(){for s in &self.sprites{if !self.scoped||self.targets.contains(&s.layer){self.lab.insert(s.layer,self.lab_edit.clone());}}}
                if ui.button("Clear experimental settings").clicked(){self.lab.retain(|id,_|self.scoped&&!self.targets.contains(id));}
                ui.separator();ui.label("Named poses");ui.text_edit_singleline(&mut self.pose_name);
                if ui.button("Capture named pose").clicked(){self.named_poses.push((self.pose_name.clone(),self.angles.clone()));}
                for (name,pose) in &self.named_poses{if ui.button(name).clicked(){self.angles=pose.clone();self.keys.insert(self.frame,pose.clone());}}
                ui.separator();ui.label("Motion scenes (session only)");ui.text_edit_singleline(&mut self.scene_name);
                if ui.button("Snapshot scene").clicked(){self.scenes.push(LabScene{name:self.scene_name.clone(),keys:self.keys.clone(),tracks:self.tracks.clone(),length:self.length,fps:self.fps});}
                let mut chosen=None;for (i,scene) in self.scenes.iter().enumerate(){if ui.button(&scene.name).clicked(){chosen=Some(i);}}
                if let Some(i)=chosen{let scene=self.scenes[i].clone();self.playing=false;self.stop_audio();self.keys=scene.keys;self.tracks=scene.tracks;self.length=scene.length;self.fps=scene.fps;self.segment_curves.clear();self.frame=0;self.sample();}
                ui.horizontal(|ui|{if ui.button("Previous frame").clicked(){self.frame=self.frame.saturating_sub(1);self.sample();}if ui.button("Next frame").clicked(){self.frame=(self.frame+1).min(self.length-1);self.sample();}});
                ui.separator();ui.label("Stripe recovery: motion keys only, every 60 seconds while editor updates");
                if ui.button("Choose recovery file").clicked(){self.recovery=rfd::FileDialog::new().set_file_name("stripe-recovery.rig").save_file();}
                if ui.button("Save recovery now").clicked(){if let Some(p)=&self.recovery{self.status=match std::fs::write(p,self.motion_text()){Ok(())=>"Stripe saved motion recovery".into(),Err(e)=>e.to_string()};}}
                if ui.button("Disable recovery").clicked(){self.recovery=None;}
            });
            ui.collapsing("CHAOS ENGINE v0.12", |ui| {
                ui.checkbox(&mut self.scoped,"Scope original Funsies to selected layers");
                ui.label("Choose targets in Layer Effects. Camera and global studio effects remain global.");
                for (i,(name,max)) in [("Spatial echoes",40.0),("Glitch slices",60.0),("Posterize",32.0),("Dither texture",100.0),("Wave warp",40.0),("Flexible tip sway",40.0)].into_iter().enumerate(){ui.add(egui::Slider::new(&mut self.chaos[i],0.0..=max).text(name));}
                if ui.button("Apply Chaos stack").clicked(){self.chaos_undo.push(self.chaos_layers.clone());if self.chaos_undo.len()>20{self.chaos_undo.remove(0);}for s in &self.sprites{if !self.scoped||self.targets.contains(&s.layer){self.chaos_layers.insert(s.layer,self.chaos);}}}
                if ui.button("Clear target Chaos stacks").clicked(){self.chaos_undo.push(self.chaos_layers.clone());self.chaos_layers.retain(|id,_|self.scoped&&!self.targets.contains(id));}
                if ui.button("Undo Chaos stack edit").clicked(){if let Some(v)=self.chaos_undo.pop(){self.chaos_layers=v;}}
                if ui.button("Save Chaos preset").clicked(){if let Some(p)=rfd::FileDialog::new().set_file_name("chaos.rigpreset").save_file(){self.status=std::fs::write(p,self.chaos.iter().map(|v|v.to_string()).collect::<Vec<_>>().join(" ")).map(|_|"Chaos preset saved".into()).unwrap_or_else(|e|e.to_string());}}
                if ui.button("Load Chaos preset").clicked(){if let Some(p)=rfd::FileDialog::new().pick_file(){let v=std::fs::read_to_string(p).ok().and_then(|t|t.split_whitespace().map(str::parse::<f32>).collect::<Result<Vec<_>,_>>().ok()).and_then(|v|<[f32;6]>::try_from(v).ok());if let Some(v)=v.filter(|v|v.iter().zip([40.,60.,32.,100.,40.,40.]).all(|(x,m)|x.is_finite()&&*x>=0.0&&*x<=m)){self.chaos=v;self.status="Preset loaded; apply to targets".into();}else{self.status="Invalid Chaos preset".into();}}}
                ui.label("Multi-pin deformation: uses pin coordinates from Experimental Studio");
                if ui.button("Append pin to targets").clicked(){for s in &self.sprites{if !self.scoped||self.targets.contains(&s.layer){let pins=self.pins.entry(s.layer).or_default();if pins.len()<16{pins.push(self.lab_edit.pin);}}}}
                if ui.button("Clear target pins").clicked(){self.pins.retain(|id,_|self.scoped&&!self.targets.contains(id));}
                ui.add(egui::Slider::new(&mut self.pose_mix,0.0..=1.0).text("Pose blend"));
                if ui.button("Blend toward last named pose").clicked(){if let Some((_,pose))=self.named_poses.last(){for (a,b) in self.angles.iter_mut().zip(pose){*a+=(*b-*a)*self.pose_mix;}self.keys.insert(self.frame,self.angles.clone());}}
                if ui.button("Mirror local pose values").clicked(){for a in self.angles.chunks_exact_mut(5){a[0]=-a[0];a[1]=-a[1];}self.keys.insert(self.frame,self.angles.clone());}
                ui.checkbox(&mut self.recording,"Record preview drags (one key per playhead frame)");
                if ui.button("Generate BPM markers").clicked(){self.beats.clear();let step=60.0*self.fps as f32/self.bpm.max(1.0);let mut t=0.0_f32;while t<self.length as f32{let f=t.round() as u32;if f<self.length&&!self.beats.contains(&f){self.beats.push(f);}t+=step.max(1.0);}}
                if ui.button("Stripe: save motion backup").clicked(){self.status=self.save_motion().unwrap_or_else(|e|e);}
                ui.label("Chaos stacks and extra pins are session-only. Echoes are spatial, not temporal. Draft preview skips pixel effects.");
            });
            ui.collapsing("CHAOS ENGINE — Experimental 2", |ui| {
                ui.label("Effect graph: linear connected nodes, top to bottom");
                let names=["Echo","Glitch","Posterize","Dither","Wave (geometry)","Sway (geometry)"];
                let mut swap=None;
                for i in 0..self.node_order.len(){let n=self.node_order[i];ui.group(|ui|{ui.horizontal(|ui|{ui.label(names[n]);if i>0 && ui.small_button("Up").clicked(){swap=Some((i,i-1));}if i+1<self.node_order.len() && ui.small_button("Down").clicked(){swap=Some((i,i+1));}});ui.add(egui::Slider::new(&mut self.chaos[n],0.0..=[40.,60.,32.,100.,40.,40.][n]));});if i+1<self.node_order.len(){ui.label("↓");}}
                if let Some((a,b))=swap{self.node_order.swap(a,b);}
                if ui.button("Apply graph to targets").clicked(){self.chaos_undo.push(self.chaos_layers.clone());for s in &self.sprites{if !self.scoped||self.targets.contains(&s.layer){self.chaos_layers.insert(s.layer,self.chaos);}}}
                if ui.button("Refresh live frame thumbnail").clicked(){match self.render_frame(){Ok(img)=>{let img=image::imageops::thumbnail(&img,240,160);let color=egui::ColorImage::from_rgba_unmultiplied([img.width() as usize,img.height() as usize],img.as_raw());self.thumbnail=Some(ctx.load_texture("chaos thumbnail",color,egui::TextureOptions::LINEAR));},Err(e)=>self.status=e}}
                if let Some(tex)=&self.thumbnail{ui.image((tex.id(),tex.size_vec2()));}
                if let Some(limits)=self.limits.get_mut(self.track){ui.label("Selected bone constraints");ui.add(egui::Slider::new(&mut limits[0],-360.0..=0.0).text("Minimum angle"));ui.add(egui::Slider::new(&mut limits[1],0.0..=360.0).text("Maximum angle"));}
                if ui.button("Key constrained pose").clicked(){for (i,l) in self.limits.iter().enumerate(){self.angles[i*5]=self.angles[i*5].clamp(l[0],l[1]);}self.keys.insert(self.frame,self.angles.clone());}
                if ui.button("Save animation project sidecar").clicked(){if let Some(p)=rfd::FileDialog::new().set_file_name("chaos.rigproject").save_file(){self.status=std::fs::write(p,self.project_text()).map(|_|"Project sidecar saved".into()).unwrap_or_else(|e|e.to_string());}}
                if ui.button("Load animation project sidecar").clicked(){if let Some(p)=rfd::FileDialog::new().pick_file(){self.status=std::fs::read_to_string(p).map_err(|e|e.to_string()).and_then(|t|self.parse_project(&t)).unwrap_or_else(|e|e);}}
                ui.separator();ui.label(format!("Render queue: {} jobs (current animation)",self.queue.len()));
                if ui.button("Queue GIF").clicked(){if let Some(p)=rfd::FileDialog::new().set_file_name("animation.gif").save_file(){self.queue.push((p,true));}}
                if ui.button("Queue PNG sequence").clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){self.queue.push((p,false));}}
                if ui.button("Render next job").clicked()&&!self.queue.is_empty(){let (p,g)=self.queue[0].clone();match self.export_to(p,g){Ok(())=>{self.queue.remove(0);self.status="Queue job finished".into();},Err(e)=>self.status=e}}
                if ui.button("Clear queue").clicked(){self.queue.clear();}
                if ui.button("Stripe: save project recovery").clicked(){if let Some(p)=rfd::FileDialog::new().set_file_name("stripe.rigproject").save_file(){self.status=std::fs::write(p,self.project_text()).map(|_|"Stripe saved project sidecar".into()).unwrap_or_else(|e|e.to_string());}}
            });
            ui.collapsing("Funsies Lab", |ui| {
                ui.checkbox(&mut self.stripe,"Stripe assistant");
                let previous_minutes = self.stripe_minutes;
                egui::ComboBox::from_label("Stripe reminder interval")
                    .selected_text(if self.stripe_minutes == 0 { "Off".to_owned() } else { format!("{} minutes", self.stripe_minutes) })
                    .show_ui(ui, |ui| {
                        for minutes in [0_u64, 2, 5, 10, 15, 30] {
                            let label = if minutes == 0 { "Off".to_owned() } else { format!("{} minutes", minutes) };
                            ui.selectable_value(&mut self.stripe_minutes, minutes, label);
                        }
                    });
                if previous_minutes != self.stripe_minutes {
                    self.stripe_last_reminder = None;
                    ctx.request_repaint();
                }
                if self.stripe {let (r,_)=ui.allocate_exact_size(vec2(100.0,55.0),egui::Sense::hover());let p=ui.painter();let c=r.center()+vec2(0.0,if self.playing{(now as f32*8.0).sin()*4.0}else{0.0});p.circle_filled(c,20.0,Color32::from_rgb(180,120,75));p.circle_filled(c+vec2(13.0,-3.0),13.0,Color32::from_rgb(220,170,110));p.circle_filled(c+vec2(6.0,-14.0),6.0,Color32::LIGHT_RED);p.circle_filled(c+vec2(18.0,-7.0),2.5,Color32::BLACK);p.circle_filled(c+vec2(25.0,0.0),2.5,Color32::LIGHT_RED);ui.label(if self.playing {"Stripe: animation in progress!"} else {"Stripe: squeak! Remember to save your motion."});}
                for (i,(name,max)) in [("Squash & stretch",0.8),("Jelly wobble",45.0),("Beat bouncer (BPM)",80.0),("Random motion",30.0),("Line boil",12.0),("Palette cycling",5.0),("Rainbow trails",30.0),("Pixelation",32.0),("Sticker outline",12.0),("Sparkle particles",20.0)].into_iter().enumerate(){ui.add(egui::Slider::new(&mut self.fun[i],0.0..=max).text(name));}
                if ui.button("Reset funsies").clicked(){self.fun=[0.0;10];}
                if ui.button("Save effect preset").clicked(){if let Some(p)=rfd::FileDialog::new().set_file_name("funsies.rigpreset").save_file(){self.status=std::fs::write(p,self.fun.iter().map(|v|v.to_string()).collect::<Vec<_>>().join(" ")).map(|_|"Preset saved".into()).unwrap_or_else(|e|e.to_string());}}
                if ui.button("Load effect preset").clicked(){if let Some(p)=rfd::FileDialog::new().pick_file(){let result=std::fs::read_to_string(p).ok().and_then(|s|s.split_whitespace().map(str::parse::<f32>).collect::<Result<Vec<_>,_>>().ok()).and_then(|v| <[f32;10]>::try_from(v).ok());if let Some(v)=result {let max=[0.8,45.0,80.0,30.0,12.0,5.0,30.0,32.0,12.0,20.0];if v.iter().enumerate().all(|(i,x)|x.is_finite()&&*x>=0.0&&*x<=max[i]){self.fun=v;self.status="Preset loaded".into();}else{self.status="Invalid preset values".into();}}else{self.status="Invalid preset".into();}}}
                if ui.button("Import UI theme").clicked(){if let Some(p)=rfd::FileDialog::new().add_filter("Rig theme",&["rigtheme"]).pick_file(){match std::fs::read_to_string(p){Ok(t)=>{let colors:Vec<_>=t.split_whitespace().filter_map(|v|u32::from_str_radix(v.trim_start_matches('#'),16).ok()).collect();if colors.len()==4 {let c=|i:usize|Color32::from_rgb((colors[i]>>16) as u8,(colors[i]>>8) as u8,colors[i] as u8);let mut visuals=egui::Visuals::dark();visuals.window_fill=c(0);visuals.panel_fill=c(1);visuals.selection.bg_fill=c(2);visuals.override_text_color=Some(c(3));ctx.set_visuals(visuals);self.status="Theme applied".into();}else{self.status="Theme requires four RGB hex colors".into();}},Err(e)=>self.status=e.to_string()}}}
                if ui.button("Reset UI theme").clicked(){ctx.set_visuals(egui::Visuals::dark());}
            });
            ui.collapsing("Animation & Effects Studio",|ui|{
                ui.label("Composite preview and export; disable mesh blending. Effects are global.");
                ui.horizontal(|ui|{if ui.button("Save FX").clicked(){if let Some(p)=rfd::FileDialog::new().set_file_name("effects.rigfx").save_file(){let mut t=self.studio.iter().map(|v|v.to_string()).collect::<Vec<_>>().join(" ");for (f,v) in &self.studio_keys{t+=&format!("\n{f} {}",v.iter().map(|x|x.to_string()).collect::<Vec<_>>().join(" "));}self.status=match std::fs::write(p,t){Ok(())=>"FX saved".into(),Err(e)=>e.to_string()};}}if ui.button("Load FX").clicked(){if let Some(p)=rfd::FileDialog::new().pick_file(){let result=(||->Result<([f32;12],std::collections::BTreeMap<u32,[f32;12]>),String>{let t=std::fs::read_to_string(p).map_err(|e|e.to_string())?;let mut lines=t.lines();let parse=|s:&str|->Result<[f32;12],String>{let v=s.split_whitespace().map(|x|x.parse::<f32>()).collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;if v.iter().any(|x|!x.is_finite()||x.abs()>10000.){return Err("Invalid FX value".into());}v.try_into().map_err(|_|"Expected 12 FX values".into())};let base=parse(lines.next().unwrap_or(""))?;let mut keys=std::collections::BTreeMap::new();for l in lines{let (f,v)=l.split_once(' ').ok_or("Invalid FX row")?;let f=f.parse::<u32>().map_err(|e|e.to_string())?;if f>=self.length{return Err("FX frame outside animation".into());}keys.insert(f,parse(v)?);}Ok((base,keys))})();match result{Ok((v,k))=>{self.studio=v;self.studio_keys=k;self.status="FX loaded".into();},Err(e)=>self.status=e}}}});

                if ui.button("Sample current effect key").clicked(){self.studio=self.studio_values();}
                for (i,(name,min,max)) in [("Camera X",-500.,500.),("Camera Y",-500.,500.),("Zoom",0.1,4.),("Camera rotation",-180.,180.),("Opacity",0.,1.),("Chromatic split",0.,30.),("Glitch bands",0.,100.),("Wave displacement",0.,60.),("Grain",0.,100.),("Ghost offset",0.,100.),("Camera shake",0.,30.),("Halftone",0.,150.)].into_iter().enumerate(){ui.add(egui::Slider::new(&mut self.studio[i],min..=max).text(name));}
                ui.horizontal_wrapped(|ui|{if ui.button("Key effects").clicked(){self.studio_keys.insert(self.frame,self.studio);}if ui.button("Delete effect key").clicked(){self.studio_keys.remove(&self.frame);}if ui.button("Reset effects").clicked(){self.studio=[0.,0.,1.,0.,1.,0.,0.,0.,0.,0.,0.,0.];self.studio_keys.clear();}if ui.button("Glitch preset").clicked(){self.studio[5]=5.;self.studio[6]=24.;self.studio[7]=3.;self.studio[8]=12.;self.studio[9]=10.;self.studio[11]=18.;self.studio_keys.insert(self.frame,self.studio);}});
                ui.horizontal_wrapped(|ui|{for f in self.studio_keys.keys().copied().collect::<Vec<_>>(){if ui.button(format!("FX {f}")).clicked(){self.frame=f;self.sample();self.studio=self.studio_values();}}});
                if ui.button("Detect audio peaks").clicked(){self.beats.clear();let mut last=0usize;for (i,chunk) in self.waveform.chunks(40).enumerate(){let peak=chunk.iter().map(|v|v.abs()).fold(0.0_f32,f32::max);if peak>0.45 && (self.beats.is_empty()||i>=last+5){let f=(i as f32*0.04*self.fps as f32).round() as u32;if f<self.length{self.beats.push(f);last=i;}}}}
                ui.horizontal_wrapped(|ui|{for f in self.beats.clone(){if ui.button(format!("Peak {f}")).clicked(){self.frame=f;self.sample();}}});
            });
            let names=["Linear","Ease in","Ease out","Smooth","Stepped","Overshoot","Elastic","Bounce","Custom curve","Spring","Cyclic","Jitter","Anticipation"];
            let before=self.easing;egui::ComboBox::from_label("Easing").selected_text(names[self.easing]).show_ui(ui,|ui|{for (i,n) in names.iter().enumerate(){ui.selectable_value(&mut self.easing,i,*n);}});if before!=self.easing {self.sample();}
            
            ui.add(egui::Slider::new(&mut self.spring,0.0..=45.0).text("Procedural wobble"));ui.add(egui::Slider::new(&mut self.damping,1.0..=12.0).text("Spring damping"));
            ui.horizontal_wrapped(|ui|{if ui.button("Save motion").clicked(){self.status=self.save_motion().unwrap_or_else(|e|e);if self.status=="Motion saved"{self.stripe_last_reminder=Some(std::time::Instant::now());}}if ui.button("Load motion").clicked(){self.status=self.load_motion().unwrap_or_else(|e|e);}if ui.button("Import MP3 / WAV / OGG").clicked(){if let Some(p)=rfd::FileDialog::new().add_filter("Audio",&["mp3","wav","ogg"]).pick_file(){self.stop_audio();self.playing=false;self.audio=Some(p);self.read_waveform();}}if ui.button("Export WebP").clicked(){self.status=self.video_export(false).unwrap_or_else(|e|e);}if ui.button("Export MP4").clicked(){self.status=self.video_export(true).unwrap_or_else(|e|e);}});
            if let Some(p)=&self.audio {ui.label(format!("Audio: {} (FFplay required)",p.display()));}
            ui.checkbox(&mut self.onion,"Onion skin (previous frame)");
            ui.checkbox(&mut self.graph,"Easing graph");
            if self.graph {
                ui.horizontal_wrapped(|ui| {
                    for (name,x,y) in [("Linear",[0.33333334,0.6666667],[0.33333334,0.6666667]),("Ease in",[0.42,1.0],[0.0,1.0]),("Ease out",[0.0,0.58],[0.0,1.0]),("Ease in-out",[0.42,0.58],[0.0,1.0]),("Overshoot",[0.25,0.65],[0.0,1.55]),("Anticipate",[0.35,0.75],[-0.55,1.0])] {
                        if ui.button(name).clicked(){self.curve_x=x;self.curve=y;self.easing=8;self.sample();}
                    }
                });
                ui.label("Edit the global curve or assign it to a property segment below.");
                ui.add(egui::Slider::new(&mut self.frequency,1.0..=20.0).text("Frequency"));
                ui.add(egui::Slider::new(&mut self.amplitude,0.0..=2.0).text("Amplitude"));
                ui.add(egui::Slider::new(&mut self.phase,0.0..=6.283185).text("Phase"));
                ui.add(egui::Slider::new(&mut self.steps,1..=32).text("Steps"));
                let (outer,response)=ui.allocate_exact_size(vec2(ui.available_width().max(100.0),220.0),egui::Sense::click_and_drag());
                let r=outer.shrink(12.0);
                let point=|t:f32,y:f32|pos2(r.left()+t*r.width(),r.bottom()-(y+1.0)/3.0*r.height());
                if response.drag_started(){if let Some(pos)=response.interact_pointer_pos(){let a=point(self.curve_x[0],self.curve[0]);let b=point(self.curve_x[1],self.curve[1]);self.graph_drag=Some(if pos.distance(a)<pos.distance(b){0}else{1});}}
                if response.dragged(){if let (Some(i),Some(pos))=(self.graph_drag,response.interact_pointer_pos()){self.curve_x[i]=((pos.x-r.left())/r.width()).clamp(0.0,1.0);self.curve[i]=((r.bottom()-pos.y)/r.height()*3.0-1.0).clamp(-1.0,2.0);self.easing=8;self.sample();}}
                if !response.dragged()&&!response.drag_started(){self.graph_drag=None;}
                let p=ui.painter().with_clip_rect(outer);p.rect_filled(outer,4.0,Color32::from_gray(30));
                for i in 0..=4{let x=i as f32/4.0;p.line_segment([point(x,-1.0),point(x,2.0)],egui::Stroke::new(1.0,Color32::from_gray(65)));}
                for y in [-1.0,0.0,1.0,2.0]{p.line_segment([point(0.0,y),point(1.0,y)],egui::Stroke::new(1.0,Color32::from_gray(75)));}
                for i in 0..128{let a=i as f32/128.0;let b=(i+1) as f32/128.0;p.line_segment([point(a,self.ease(a)),point(b,self.ease(b))],egui::Stroke::new(2.0,Color32::LIGHT_GREEN));}
                for i in 0..2{let h=point(self.curve_x[i],self.curve[i]);let end=point(i as f32,i as f32);p.line_segment([end,h],egui::Stroke::new(1.5,Color32::LIGHT_BLUE));p.circle_filled(h,6.0,Color32::LIGHT_BLUE);p.circle_filled(end,4.0,Color32::WHITE);}
                ui.horizontal_wrapped(|ui|{ui.label("Time → / Progress ↑");for i in 0..2{if ui.add(egui::DragValue::new(&mut self.curve_x[i]).range(0.0..=1.0).speed(0.01).prefix(format!("X{} ",i+1))).changed(){self.easing=8;self.sample();}if ui.add(egui::DragValue::new(&mut self.curve[i]).range(-1.0..=2.0).speed(0.01).prefix(format!("Y{} ",i+1))).changed(){self.easing=8;self.sample();}}});
            }
            ui.checkbox(&mut self.skeleton,"Preview skeleton");
            ui.checkbox(&mut self.ik,"IK: drag selected bone tip in preview");
            ui.label("IK off: drag preview to rotate the selected Bone track safely.");
            ui.add(egui::Slider::new(&mut self.mesh_strength,0.0..=1.0).text("Joint mesh blending (experimental export)"));
            if !self.waveform.is_empty(){let (r,_)=ui.allocate_exact_size(vec2(ui.available_width().max(100.0),55.0),egui::Sense::hover());let p=ui.painter().with_clip_rect(r);p.rect_filled(r,0.0,Color32::from_gray(35));let count=((self.length as f32/self.fps as f32)*1000.0) as usize;for x in 0..256 {let a=x*count/256;let b=((x+1)*count/256).min(self.waveform.len());if a>=b {continue;}let peak=self.waveform[a..b].iter().fold(0.0_f32,|m,v|m.max(v.abs()));let px=r.left()+x as f32/256.0*r.width();p.line_segment([pos2(px,r.center().y-peak*25.0),pos2(px,r.center().y+peak*25.0)],egui::Stroke::new(1.0,Color32::LIGHT_GREEN));}}

            ui.horizontal_wrapped(|ui|{
                if ui.button(if self.playing {"Pause"}else{"Play"}).clicked(){self.playing=!self.playing;self.clock=now;self.start_frame=self.frame;self.sample();self.stop_audio();if self.playing {self.start_audio();}}
                ui.checkbox(&mut self.looping,"Loop");ui.checkbox(&mut self.pingpong,"Ping-pong");
                ui.checkbox(&mut self.continuous_audio,"Continuous audio");
                ui.add_enabled(!self.playing,egui::DragValue::new(&mut self.fps).range(1..=60).prefix("FPS "));
                let min_len=self.keys.keys().next_back().copied().unwrap_or(0)+1;
                ui.add_enabled(!self.playing,egui::DragValue::new(&mut self.length).range(min_len.max(2)..=600).prefix("Frames "));
            });
            self.frame=self.frame.min(self.length-1);
            if ui.add_enabled(!self.playing,egui::Slider::new(&mut self.frame,0..=self.length-1).text("Frame (0-based)")).changed(){self.sample();}
            ui.horizontal_wrapped(|ui|{ui.label("Keys:");let frames:Vec<u32>=self.keys.keys().copied().collect();for f in frames {if ui.add_enabled(!self.playing,egui::Button::new(f.to_string())).clicked(){self.frame=f;self.sample();}}});
            ui.add_enabled_ui(!self.playing,|ui|{
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Copy pose").clicked(){self.clipboard=Some(self.angles.clone());}
                    if ui.button("Paste pose").clicked(){if let Some(p)=&self.clipboard{self.angles=p.clone();}}
                    if ui.button("Repeat clip x2").clicked(){let n=self.length;if n<=300 {let saved=self.frame;self.frame=n-1;self.sample();self.keys.entry(n-1).or_insert_with(||self.angles.clone());self.frame=saved;let old=self.keys.clone();for (f,p) in old{self.keys.insert(f+n,p);}self.length=n*2;self.sample();}else{self.status="Repeat would exceed 600 frames".into();}}
                    if ui.button("Headbop preset").clicked(){let base=self.angles.clone();for j in 0..=4 {let f=(self.length-1)*j/4;let mut p=base.clone();if j%2==1 {for (i,b) in self.bones.iter().enumerate(){if b.name.to_lowercase().contains("head"){p[i*5+2]-=3.0;}}}self.keys.insert(f,p);}self.sample();}
                });
                egui::ComboBox::from_label("Bone track").selected_text(&self.bones[self.track].name).show_ui(ui,|ui|{for (i,b) in self.bones.iter().enumerate(){ui.selectable_value(&mut self.track,i,&b.name);}});
                ui.separator();ui.label("Independent property tracks");
                let props=["Rotation","Position X","Position Y","Scale X","Scale Y"];
                egui::ComboBox::from_label("Property").selected_text(props[self.property]).show_ui(ui,|ui|{for (i,n) in props.iter().enumerate(){ui.selectable_value(&mut self.property,i,*n);}});
                let k=self.track*5+self.property;
                ui.checkbox(&mut self.auto_key,"Auto-key property");
                let changed=ui.add(egui::DragValue::new(&mut self.angles[k]).speed(0.1).prefix("Value ")).changed();
                if changed && self.auto_key {self.tracks.entry(k).or_default().insert(self.frame,self.angles[k]);}
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Key property").clicked(){self.tracks.entry(k).or_default().insert(self.frame,self.angles[k]);}
                    if ui.button("Delete property key").clicked(){if let Some(t)=self.tracks.get_mut(&k){t.remove(&self.frame);}self.segment_curves.remove(&(k,self.frame));self.sample();}
                    if ui.button("Assign graph to segment").clicked(){let mut c=self.curve_settings();if self.easing==4{c[5]=self.steps as f32;}if let Some((&f,_))=self.tracks.get(&k).and_then(|t|t.range(..=self.frame).next_back()){self.segment_curves.insert((k,f),c);self.sample();}}
                    if ui.button("Copy graph").clicked(){self.curve_clip=Some(self.curve_settings());}
                    if ui.button("Paste graph").clicked(){if let Some(c)=self.curve_clip{self.easing=c[0] as usize;self.curve_x=[c[1],c[2]];self.curve=[c[3],c[4]];self.frequency=c[5];self.amplitude=c[6];self.phase=c[7];self.damping=c[8];self.sample();}}
                });
                ui.add(egui::Slider::new(&mut self.bpm,30.0..=300.0).text("BPM grid"));
                for (j,name) in props.iter().enumerate(){let idx=self.track*5+j;let (r,resp)=ui.allocate_exact_size(vec2(ui.available_width().max(100.0),24.0),egui::Sense::click());let p=ui.painter();p.rect_filled(r,2.0,Color32::from_gray(if j==self.property{55}else{32}));let left=r.left()+85.0;let width=(r.right()-left).max(1.0);let x=|f:f32|left+f/(self.length-1) as f32*width;p.text(r.left_center(),egui::Align2::LEFT_CENTER,*name,egui::FontId::proportional(11.0),Color32::WHITE);let beat=self.fps as f32*60.0/self.bpm;for n in 0..=((self.length as f32/beat) as u32).min(600){let xx=x(n as f32*beat);p.line_segment([pos2(xx,r.top()),pos2(xx,r.bottom())],egui::Stroke::new(1.0,Color32::DARK_GRAY));}if let Some(t)=self.tracks.get(&idx){for &f in t.keys(){p.circle_filled(pos2(x(f as f32),r.center().y),4.0,Color32::LIGHT_GREEN);}}p.line_segment([pos2(x(self.frame as f32),r.top()),pos2(x(self.frame as f32),r.bottom())],egui::Stroke::new(1.0,Color32::YELLOW));if resp.clicked(){self.property=j;if let Some(q)=resp.interact_pointer_pos(){self.frame=(((q.x-left)/width).clamp(0.0,1.0)*(self.length-1) as f32).round() as u32;self.sample();}}}
                let (r,response)=ui.allocate_exact_size(vec2(ui.available_width().max(100.0),38.0),egui::Sense::click());
                let painter=ui.painter().with_clip_rect(r);painter.rect_filled(r,0.0,Color32::from_gray(35));
                let x=|f:u32|r.left()+f as f32/(self.length-1) as f32*r.width();
                for f in self.keys.keys(){painter.circle_filled(pos2(x(*f),r.center().y),4.0,Color32::LIGHT_GREEN);}
                painter.line_segment([pos2(x(self.frame),r.top()),pos2(x(self.frame),r.bottom())],egui::Stroke::new(2.0,Color32::YELLOW));
                if response.clicked(){if let Some(p)=response.interact_pointer_pos(){self.frame=(((p.x-r.left())/r.width()).clamp(0.0,1.0)*(self.length-1) as f32).round() as u32;self.sample();}}
                ui.horizontal(|ui|{let limit=&mut self.limits[self.track];ui.add(egui::DragValue::new(&mut limit[0]).range(-360.0..=360.0).prefix("IK min "));ui.add(egui::DragValue::new(&mut limit[1]).range(-360.0..=360.0).prefix("IK max "));if limit[0]>limit[1]{limit[1]=limit[0];}});
                ui.horizontal_wrapped(|ui|{if ui.button("Key selected bone").clicked(){let pose=self.angles.clone();let k=self.track*5;self.sample();self.angles[k..k+5].copy_from_slice(&pose[k..k+5]);self.keys.insert(self.frame,self.angles.clone());}if ui.button("Move key left").clicked() && self.frame>0 && !self.keys.contains_key(&(self.frame-1)){if let Some(p)=self.keys.remove(&self.frame){self.frame-=1;self.keys.insert(self.frame,p);self.sample();}}if ui.button("Move key right").clicked() && self.frame+1<self.length && !self.keys.contains_key(&(self.frame+1)){if let Some(p)=self.keys.remove(&self.frame){self.frame+=1;self.keys.insert(self.frame,p);self.sample();}}});
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Add / update keyframe").clicked(){self.keys.insert(self.frame,self.angles.clone());}
                    if ui.button("Delete keyframe").clicked(){self.keys.remove(&self.frame);self.sample();}
                    if ui.button("Reset pose").clicked(){self.angles.fill(0.0);}
                });
                ui.group(|ui|{
                    for (i,b) in self.bones.iter().enumerate(){let k=i*5;ui.collapsing(&b.name,|ui|{ui.add(egui::Slider::new(&mut self.angles[k],-360.0..=360.0).text("Rotation"));for (j,label) in [(1,"X"),(2,"Y")] {ui.add(egui::DragValue::new(&mut self.angles[k+j]).prefix(label));}for (j,label) in [(3,"Scale X offset"),(4,"Scale Y offset")] {ui.add(egui::Slider::new(&mut self.angles[k+j],-0.95..=2.0).text(label));}if ui.button("Squash").clicked(){self.angles[k+3]=0.25;self.angles[k+4]=-0.2;}if ui.button("Stretch").clicked(){self.angles[k+3]=-0.2;self.angles[k+4]=0.25;}});}
                    ui.horizontal(|ui|{if ui.button("Store pose").clicked(){self.poses.push(self.angles.clone());}for (i,p) in self.poses.iter().enumerate(){if ui.button(format!("Pose {}",i+1)).clicked(){self.angles=p.clone();}}});
                    ui.horizontal(|ui|{if ui.button("Bounce preset").clicked(){self.preset(false);}if ui.button("Shake preset").clicked(){self.preset(true);}});
                });
            });
            });
        });if !open {self.stop_audio();}open
    }
}

impl Drop for Animation {fn drop(&mut self){self.stop_audio();}}
