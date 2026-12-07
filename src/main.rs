#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod collector;
mod model;
mod metrics;
use collector::{Secret, Shared, State};
use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use model::{Action, Profile, Session, Snapshot};
use std::{collections::HashMap, sync::{Arc, Mutex}, time::Duration};
use tokio::{runtime::Runtime, task::JoinHandle, sync::Notify};
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

struct Worker { task: JoinHandle<()>, state: Shared, secret: Secret, wake: Arc<Notify> }
impl Drop for Worker { fn drop(&mut self) { self.task.abort(); } }
struct Editor { p: Profile, original: Option<Profile>, password: Zeroizing<String>, allow_plain: bool }
struct Confirm { profile: Uuid, session: Session, action: Action, typed: String, instance: String, allow_plain: bool }
struct SaveQuery { path: String, query: String, error: String }
#[derive(Default)]
struct RowCache {
    snapshot: Option<Arc<Snapshot>>,
    metrics: Option<Arc<metrics::Metrics>>,
    filter: String,
    flags: (bool,bool,bool),
    sort: usize,
    descending: bool,
    indices: Arc<Vec<usize>>,
}
impl RowCache {
    fn visible(&mut self,snap:&Arc<Snapshot>,metrics:Option<&Arc<metrics::Metrics>>,filter:&str,flags:(bool,bool,bool),sort:usize,descending:bool)->Arc<Vec<usize>>{
        // Only PID I/O ordering depends on the separately sampled metrics.
        let metrics=if matches!(sort,11|12){metrics}else{None};
        let same_metrics=match (&self.metrics,metrics){(Some(a),Some(b))=>Arc::ptr_eq(a,b),(None,None)=>true,_=>false};
        if self.snapshot.as_ref().is_some_and(|v|Arc::ptr_eq(v,snap))
            &&same_metrics&&self.filter==filter&&self.flags==flags&&self.sort==sort&&self.descending==descending {
            return self.indices.clone();
        }
        let normalized=filter.trim().to_lowercase();
        let mut rows:Vec<usize>=snap.sessions.iter().enumerate()
            .filter(|(_,s)|(!flags.0||s.state=="active")&&(!flags.1||s.wait_type=="Lock")&&(!flags.2||s.is_slow_query())&&s.matches_normalized(&normalized))
            .map(|(i,_)|i).collect();
        // Cache sort keys once per row for PG18 I/O columns.
        let rates:Vec<f64>=if matches!(sort,11|12){
            snap.sessions.iter().map(|s|metrics.and_then(|m|m.pid_rate(s.pid,&s.started)).map(|r|r[sort-11]).unwrap_or(-1.0)).collect()
        }else{Vec::new()};
        rows.sort_unstable_by(|&ai,&bi|{
            let a=&snap.sessions[ai];let b=&snap.sessions[bi];
            let ord=match sort{
                0=>a.pid.cmp(&b.pid),1=>a.db.cmp(&b.db),2=>a.user.cmp(&b.user),3=>a.app.cmp(&b.app),4=>a.ip.cmp(&b.ip),
                5=>a.state.cmp(&b.state),6=>a.wait.cmp(&b.wait),
                7=>a.query_age.unwrap_or(-1.0).total_cmp(&b.query_age.unwrap_or(-1.0)),
                8=>a.xact_age.unwrap_or(-1.0).total_cmp(&b.xact_age.unwrap_or(-1.0)),
                9=>a.blockers.len().cmp(&b.blockers.len()),11|12=>rates[ai].total_cmp(&rates[bi]),_=>a.query.cmp(&b.query)
            };
            (if descending{ord.reverse()}else{ord}).then(a.pid.cmp(&b.pid)).then(ai.cmp(&bi))
        });
        self.snapshot=Some(snap.clone());self.metrics=metrics.cloned();self.filter=filter.into();self.flags=flags;
        self.sort=sort;self.descending=descending;self.indices=Arc::new(rows);self.indices.clone()
    }
}
struct App {
    runtime: Runtime, profiles: Vec<Profile>, workers: HashMap<Uuid, Worker>, selected: Option<Uuid>,
    editor: Option<Editor>, password: Zeroizing<String>, filter: String, only_active: bool, locks_only: bool, slow_only: bool,
    selected_session: Option<(i32,String)>, frozen: Option<State>, sort: usize, descending: bool, dark: bool,
    admin: bool, confirm: Option<Confirm>, action_busy: bool, action_result: Arc<Mutex<Option<Result<String,String>>>>,
    message: String, storage_ok: bool, plain_confirm: bool, save_query: Option<SaveQuery>, row_cache: RowCache,
}
fn color(s: &Session, dark:bool) -> Color32 { match s.status() {
    "LOCK" => Color32::from_rgb(234,85,85), "IDLE IN TX"=>Color32::from_rgb(186,122,225),
    "I/O"=>Color32::from_rgb(219,170,65), "VACUUM"=>Color32::from_rgb(82,156,230),
    "ACTIVE"=>Color32::from_rgb(70,177,116), "WAIT"=>Color32::from_rgb(219,170,65), _=>if dark{Color32::from_rgb(194,200,210)}else{Color32::from_rgb(88,94,104)} } }
fn theme(dark: bool) -> egui::Visuals {
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    if dark {
        v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(222, 226, 232);
        v.widgets.inactive.fg_stroke.color = Color32::from_rgb(225, 229, 235);
        v.widgets.hovered.fg_stroke.color = Color32::WHITE;
        v.widgets.active.fg_stroke.color = Color32::WHITE;
        v.widgets.open.fg_stroke.color = Color32::WHITE;
    }
    v
}
fn duration_color(s: &Session, dark: bool) -> Option<Color32> {
    use model::QueryAgeBand::*;
    match s.query_age_band() {
        Normal => None,
        Green => Some(if dark {Color32::from_rgb(112, 222, 143)} else {Color32::from_rgb(0, 115, 42)}),
        Yellow => Some(if dark {Color32::from_rgb(255, 215, 93)} else {Color32::from_rgb(145, 94, 0)}),
        Red => Some(if dark {Color32::from_rgb(255, 119, 119)} else {Color32::from_rgb(181, 28, 28)}),
    }
}
fn highlighted(text: String, shade: Option<Color32>) -> RichText {
    let t = RichText::new(text);
    if let Some(c) = shade {t.color(c).strong()} else {t}
}
fn number(x:Option<f64>)->String{x.map(|v|format!("{v:.1}")).unwrap_or_else(||"—".into())}
fn bytes(x:Option<f64>)->String{
    let Some(v)=x else{return "—".into();};
    if v>=1024.0*1024.0*1024.0{format!("{:.2} GiB/s",v/(1024.0*1024.0*1024.0))}
    else if v>=1024.0*1024.0{format!("{:.2} MiB/s",v/(1024.0*1024.0))}
    else if v>=1024.0{format!("{:.1} KiB/s",v/1024.0)}
    else{format!("{v:.0} B/s")}
}
/// Elapsed time with total hours, not a clock time. Preserve raw duration for sorting.
fn query_duration(x: Option<f64>) -> String {
    match x {
        Some(v) if v.is_finite() && v < u64::MAX as f64 => {
            let seconds = v.max(0.0).floor() as u64;
            format!("{:02}:{:02}:{:02}", seconds / 3600, (seconds / 60) % 60, seconds % 60)
        }
        _ => "—".into(),
    }
}
fn age(x: Option<f64>) -> String { match x { Some(v) if v.is_finite() => format!("{:.1}s",v.max(0.0)), _=>"—".into() } }
impl App {
    fn new(runtime: Runtime, ctx: &egui::Context) -> Self {
        ctx.set_visuals(theme(true));
        let (profiles,storage_ok,message)=match model::load_profiles(){Ok(p)=>(p,true,String::new()),Err(e)=>(vec![],false,e)};
        let selected=profiles.first().map(|p|p.id);
        Self {runtime,profiles,workers:HashMap::new(),selected,editor:None,password:Zeroizing::new(String::new()),filter:String::new(),only_active:false,locks_only:false,slow_only:false,selected_session:None,frozen:None,sort:7,descending:true,dark:true,admin:false,confirm:None,action_busy:false,action_result:Arc::new(Mutex::new(None)),message,storage_ok,plain_confirm:false,save_query:None,row_cache:RowCache::default()}
    }
    fn choose(&mut self,id:Uuid) { if self.selected!=Some(id) { self.selected=Some(id); self.password.zeroize(); self.selected_session=None; self.frozen=None; self.admin=false; self.confirm=None; self.plain_confirm=false; } }
    fn persist(&mut self, next: Vec<Profile>) -> bool {
        if self.storage_ok { match model::save_profiles(&next) { Ok(())=>{},Err(e)=>{self.message=format!("Perfis não salvos: {e}"); return false;} } }
        else { self.message="Perfis somente nesta sessão: arquivo original preservado.".into(); }
        self.profiles=next; true
    }
    fn start(&mut self,p:Profile,ctx:&egui::Context) {
        if self.workers.contains_key(&p.id) {return;}
        if !p.tls && !self.plain_confirm {self.message="Confirme a conexão sem TLS (somente laboratório).".into();return;}
        let password=if !self.password.is_empty(){self.password.to_string()}else if p.remember && p.tls { match model::get_password(&p){Ok(v)=>v,Err(e)=>{self.message=e;return;}} }else{self.message="Informe a senha.".into();return;};
        let secret=Arc::new(Zeroizing::new(password)); self.password.zeroize(); self.plain_confirm=false;
        if p.remember && p.tls && self.storage_ok { if let Err(e)=model::store_password(&p,secret.as_str()) {self.message=e;return;} }
        let state=Arc::new(Mutex::new(State::default())); let wake=Arc::new(Notify::new());
        let task=self.runtime.spawn(collector::run(p.clone(),secret.clone(),state.clone(),wake.clone(),ctx.clone()));
        self.workers.insert(p.id,Worker{task,state,secret,wake}); self.message.clear(); self.admin=false; self.frozen=None;
    }
    fn current(&self)->Option<State>{ self.selected.and_then(|id|self.workers.get(&id)).map(|w|w.state.lock().unwrap().clone()) }
    fn disconnect(&mut self,id:Uuid){ self.workers.remove(&id); self.row_cache=RowCache::default(); self.selected_session=None; self.frozen=None; self.admin=false; self.confirm=None; }
    fn profile_editor(&mut self,ctx:&egui::Context) {
        let Some(mut ed)=self.editor.take() else{return;};
        let mut open=true; let mut save=false; let mut cancel=false;
        egui::Window::new("Perfil de conexão").open(&mut open).collapsible(false).resizable(false).show(ctx,|ui|{
            egui::Grid::new("profile_form").num_columns(2).spacing([12.0,8.0]).show(ui,|ui|{
                ui.label("Nome");ui.text_edit_singleline(&mut ed.p.name);ui.end_row();
                ui.label("Host DNS / IP");ui.text_edit_singleline(&mut ed.p.host);ui.end_row();
                ui.label("Porta");ui.add(egui::DragValue::new(&mut ed.p.port).range(1..=65535));ui.end_row();
                ui.label("Banco");ui.text_edit_singleline(&mut ed.p.database);ui.end_row();
                ui.label("Usuário");ui.text_edit_singleline(&mut ed.p.user);ui.end_row();
                ui.label("Senha (opcional)");ui.add(egui::TextEdit::singleline(&mut *ed.password).password(true));ui.end_row();
                ui.label("Intervalo");ui.add(egui::DragValue::new(&mut ed.p.interval).range(1..=60).suffix(" s"));ui.end_row();
                ui.label("TLS");ui.checkbox(&mut ed.p.tls,"Exigir e validar certificado");ui.end_row();
                ui.label("CA PEM adicional");ui.add_enabled(ed.p.tls,egui::TextEdit::singleline(&mut ed.p.ca_file));ui.end_row();
                ui.label("Credenciais");ui.add_enabled(cfg!(windows)&&self.storage_ok,egui::Checkbox::new(&mut ed.p.remember,"Salvar no Credential Manager"));ui.end_row();
            });
            if !ed.p.tls {ui.colored_label(Color32::YELLOW,"Sem TLS: tráfego e SQL podem ser interceptados.");ui.checkbox(&mut ed.allow_plain,"Aceito usar este perfil apenas em rede de laboratório");}
            ui.horizontal(|ui|{save=ui.add_enabled(ed.p.tls||ed.allow_plain,egui::Button::new("Salvar perfil")).clicked();cancel=ui.button("Cancelar").clicked();});
        });
        if !open||cancel{return;}
        if save {
            if let Err(e)=ed.p.validate(){self.message=e;self.editor=Some(ed);return;}
            if !ed.p.tls {ed.p.remember=false;}
            if let Some(old)=&ed.original {
                if self.workers.contains_key(&old.id){self.message="Desconecte antes de editar.".into();self.editor=Some(ed);return;}
                if old.remember && (!ed.p.remember || old.host!=ed.p.host || old.port!=ed.p.port || old.user!=ed.p.user || old.database!=ed.p.database || old.tls!=ed.p.tls || old.ca_file!=ed.p.ca_file) {
                    if let Err(e)=model::delete_password(old){self.message=e;self.editor=Some(ed);return;}
                }
            }
            let mut next=self.profiles.clone(); if let Some(v)=next.iter_mut().find(|v|v.id==ed.p.id){*v=ed.p.clone();}else{next.push(ed.p.clone());}
            if self.persist(next) {self.choose(ed.p.id);self.password.zeroize();self.password=ed.password;self.plain_confirm=false;}
            else {self.editor=Some(ed);}
        }else{self.editor=Some(ed);}
    }
    fn sidebar(&mut self,ctx:&egui::Context){
        egui::SidePanel::left("servers").resizable(true).default_width(235.0).min_width(165.0).show(ctx,|ui|{
            ui.heading("Servidores");
            if ui.button("+ Novo perfil").clicked(){self.editor=Some(Editor{p:Profile::default(),original:None,password:Zeroizing::new(String::new()),allow_plain:false});}
            ui.separator();
            let mut picked=None;
            egui::ScrollArea::vertical().id_salt("profiles").max_height(ui.available_height()-75.0).show(ui,|ui|{
                for p in &self.profiles {
                    let state=self.workers.get(&p.id).map(|w|w.state.lock().unwrap().clone());
                    let (dot,c)=match state {Some(s) if s.online=>("●",Color32::from_rgb(70,177,116)),Some(_)=>("●",Color32::YELLOW),None=>("○",Color32::GRAY)};
                    ui.horizontal(|ui|{ui.colored_label(c,dot);if ui.selectable_label(self.selected==Some(p.id),&p.name).clicked(){picked=Some(p.id);}});
                    ui.small(format!("{}:{} / {}",p.host,p.port,p.database));
                }
            });
            if let Some(id)=picked{self.choose(id);}
            ui.separator();ui.small(format!("{} conexões monitoradas",self.workers.len()));
            if ui.checkbox(&mut self.dark,"Tema escuro").changed(){ctx.set_visuals(theme(self.dark));}
        });
    }
    fn request_cancel(&mut self, profile: Uuid, instance: &str, s: &Session, action: Action) {
        self.confirm=Some(Confirm{profile,session:s.clone(),action,typed:String::new(),instance:instance.to_owned(),allow_plain:false});
    }
    fn copy_query(&mut self, ctx:&egui::Context, s:&Session) {
        ctx.copy_text(s.query.clone());
        self.message=format!("SQL capturado do PID {} copiado para a área de transferência.",s.pid);
    }
    fn request_save(&mut self,s:&Session){
        let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d|d.as_millis()).unwrap_or(0);
        let filename=format!("query_{}_{}.sql",s.pid,stamp);
        let path=model::data_dir().map(|dir|dir.join(&filename).to_string_lossy().into_owned()).unwrap_or(filename);
        self.save_query=Some(SaveQuery{path,query:s.query.clone(),error:String::new()});
    }
    fn save_window(&mut self,ctx:&egui::Context){
        let Some(mut save)=self.save_query.take() else{return;};
        let mut open=true;let mut write=false;let mut cancel=false;
        egui::Window::new("Salvar consulta SQL").open(&mut open).collapsible(false).default_width(620.0).show(ctx,|ui|{
            ui.label("Caminho completo do arquivo .sql (UTF-8):");
            ui.add(egui::TextEdit::singleline(&mut save.path).desired_width(f32::INFINITY));
            ui.label("O arquivo poderá conter dados sensíveis. Nenhum SQL será executado. Arquivos existentes não serão sobrescritos.");
            if !save.error.is_empty(){ui.colored_label(Color32::from_rgb(255,119,119),&save.error);}
            ui.horizontal(|ui|{write=ui.add_enabled(!save.path.trim().is_empty(),egui::Button::new("Salvar")).clicked();cancel=ui.button("Cancelar").clicked();});
        });
        if !open||cancel{return;}
        if write {
            use std::io::Write;
            let result=std::fs::OpenOptions::new().write(true).create_new(true).open(save.path.trim())
                .and_then(|mut f|{f.write_all(save.query.as_bytes())?;f.sync_all()});
            match result {
                Ok(())=>{self.message=format!("SQL salvo em {}",save.path.trim());return;}
                Err(e)=>{save.error=format!("Não foi possível salvar: {e}. Se houve falha durante a gravação, confira eventual arquivo parcial.");}
            }
        }
        self.save_query=Some(save);
    }
    fn confirm_window(&mut self,ctx:&egui::Context){
        let Some(mut c)=self.confirm.take()else{return;}; let mut open=true;let mut send=false;let mut cancel=false;
        let target=self.profiles.iter().find(|p|p.id==c.profile).cloned();
        egui::Window::new("Confirmar operação administrativa").open(&mut open).collapsible(false).show(ctx,|ui|{
            ui.colored_label(Color32::from_rgb(234,85,85),c.action.label());
            if let Some(p)=&target {ui.label(format!("Servidor: {} ({}:{})",p.name,p.host,p.port));}
            ui.label(format!("PID: {} | Usuário: {} | Banco: {}",c.session.pid,c.session.user,c.session.db));
            ui.label("A operação pode interromper trabalho e provocar rollback. Digite o PID para confirmar.");
            if target.as_ref().is_some_and(|p|!p.tls){
                ui.colored_label(Color32::from_rgb(255,170,85),"SEM TLS: a identidade do servidor não é autenticada; dados e comandos podem ser interceptados ou alterados.");
                ui.checkbox(&mut c.allow_plain,"Confirmo que uso uma rede privada/VPN confiável e aceito o risco apenas para este cancelamento.");
            }
            if c.action==Action::Cancel {
                ui.label("SQL capturado para confirmação:");
                egui::ScrollArea::vertical().id_salt("confirm_sql").max_height(110.0).show(ui,|ui|{ui.add(egui::Label::new(RichText::new(&c.session.query).monospace()).wrap());});
            }
            ui.text_edit_singleline(&mut c.typed);
            ui.horizontal(|ui|{send=ui.add_enabled(c.typed.trim()==c.session.pid.to_string()&&!self.action_busy&&target.as_ref().is_some_and(|p|p.tls||(c.action==Action::Cancel&&c.allow_plain)),egui::Button::new("Executar")).clicked();cancel=ui.button("Voltar").clicked();});
        });
        if !open||cancel{return;}
        if send {
            if let (Some(p),Some(w))=(target,self.workers.get(&c.profile)){
                let live=w.state.lock().unwrap().clone();
                let fresh=live.online&&live.last.is_some_and(|t|t.elapsed()<Duration::from_secs(p.interval*2+8));
                let same=live.snapshot.as_ref().is_some_and(|snap|snap.sessions.iter().any(|s|s.key()==c.session.key()&&(c.action!=Action::Cancel||s.query_started==c.session.query_started)));
                if !self.admin||self.selected!=Some(c.profile)||self.frozen.is_some()||!fresh||!same {self.message="Sessão alterada, indisponível ou desatualizada; operação abortada.".into();return;}
                let Some(identity)=live.identity else {self.message="Identidade do servidor indisponível".into();return;};
                if identity.instance!=c.instance||(!p.tls&&(c.action!=Action::Cancel||!c.allow_plain)){self.message="Instância alterada ou autorização de transporte ausente; ação abortada.".into();return;}
                let expected_instance=c.instance;
                let allow_plain=c.allow_plain;
                let secret=w.secret.clone();let result=self.action_result.clone();let repaint=ctx.clone();self.action_busy=true;self.admin=false;
                self.runtime.spawn(async move {let value=collector::perform(p,secret,c.session,expected_instance,c.action,allow_plain).await;*result.lock().unwrap()=Some(value);repaint.request_repaint();});
            }
        }else{self.confirm=Some(c);}
    }
    fn monitor(&mut self,ui:&mut egui::Ui,ctx:&egui::Context,p:&Profile){
        let Some(live)=self.current()else{
            ui.heading(&p.name);ui.label(format!("{}@{}:{}/{}",p.user,p.host,p.port,p.database));
            ui.horizontal(|ui|{ui.label("Senha");ui.add(egui::TextEdit::singleline(&mut *self.password).password(true).hint_text(if p.remember{"Usar credencial salva"}else{"Informe a senha"}));});
            if !p.tls{ui.checkbox(&mut self.plain_confirm,"Confirmo conexão sem TLS (laboratório)");}
            ui.horizontal(|ui|{
                if ui.button("Conectar").clicked(){self.start(p.clone(),ctx);}
                if ui.button("Editar").clicked(){self.editor=Some(Editor{p:p.clone(),original:Some(p.clone()),password:Zeroizing::new(String::new()),allow_plain:false});}
                if p.remember&&ui.button("Esquecer senha").clicked(){match model::delete_password(p){Ok(())=>self.message="Credencial excluída.".into(),Err(e)=>self.message=e}}
                // Explicitly labelled removal; no server operation.
                if ui.button("Excluir perfil local").clicked(){match model::delete_password(p){Ok(())=>{let next=self.profiles.iter().filter(|v|v.id!=p.id).cloned().collect();if self.persist(next){self.selected=self.profiles.first().map(|v|v.id);self.password.zeroize();}},Err(e)=>self.message=e}}
            });return;
        };
        let mut disconnect=false;
        ui.horizontal_wrapped(|ui|{
            ui.heading(&p.name);
            ui.colored_label(if live.online{Color32::from_rgb(70,177,116)}else{Color32::YELLOW},&live.message);
            if let Some(id)=&live.identity {ui.label(format!("PG {} · {} · {}",id.version,id.user,if id.superuser{"SUPERUSER"}else if id.read_all{"MONITOR"}else{"VISIBILIDADE LIMITADA"}));if id.replica{ui.label("RÉPLICA");}}
            ui.label(if p.tls{"TLS validado"}else{"SEM TLS"});
            disconnect=ui.button("Desconectar").clicked();
        });
        if disconnect{self.disconnect(p.id);return;}
        let fresh=live.online&&live.last.is_some_and(|t|t.elapsed()<Duration::from_secs(p.interval*2+8));
        let allowed=fresh&&live.identity.as_ref().is_some_and(|v|v.superuser||v.can_signal)&&self.frozen.is_none()&&!self.action_busy;
        if !allowed {self.admin=false;self.confirm=None;}
        ui.horizontal_wrapped(|ui|{
            if ui.button(if self.frozen.is_some(){"Retomar"}else{"Pausar visualização"}).clicked()||(!ctx.wants_keyboard_input()&&ctx.input(|i|i.key_pressed(egui::Key::Space))) {
                if self.frozen.is_some(){self.frozen=None;}else{self.frozen=Some(live.clone());self.admin=false;self.confirm=None;}
            }
            if ui.button("Atualizar (F5)").clicked()||ctx.input(|i|i.key_pressed(egui::Key::F5)){if let Some(w)=self.workers.get(&p.id){w.wake.notify_one();}}
            ui.add_enabled(allowed&&self.frozen.is_none(),egui::Checkbox::new(&mut self.admin,if p.tls{"Habilitar ação administrativa"}else{"Habilitar cancelamento (sem TLS)"}));
            if self.admin{ui.colored_label(Color32::YELLOW,"ADMINISTRATIVO");}else{ui.label("Monitor somente leitura");}
            if self.action_busy{ui.spinner();ui.label("Ação em andamento");}
        });
        let display=self.frozen.clone().unwrap_or_else(||live.clone());
        if self.frozen.is_some(){ui.colored_label(Color32::YELLOW,"VISUALIZAÇÃO CONGELADA — coleta continua em segundo plano.");}
        else if !fresh{ui.colored_label(Color32::YELLOW,"Dados ausentes ou desatualizados; ações indisponíveis.");}
        if let Some(t)=display.last{ui.small(format!("Última amostra: {:.1}s atrás",t.elapsed().as_secs_f64()));}
        let Some(snap)=display.snapshot else{ui.spinner();return;};
        let instance=display.identity.as_ref().map(|id|id.instance.as_str()).unwrap_or("");
        if let Some(m)=display.metrics.as_deref(){
            self.metrics_bar(ui,m);
        }else{ui.small("Métricas PostgreSQL: aguardando primeira coleta.");}
        self.activity(ui,ctx,&snap,p,instance,display.metrics.as_ref());
    }
    fn eligible(&self,s:&Session,instance:&str)->bool{
        self.admin&&self.frozen.is_none()&&!self.action_busy&&!instance.is_empty()&&s.kind=="client backend"&&!s.started.is_empty()&&!s.app.starts_with("PGActivity-RS ")
    }
    fn query_menu(&mut self,ui:&mut egui::Ui,ctx:&egui::Context,s:&Session,p:&Profile,instance:&str){
        if ui.add_enabled(!s.query.is_empty(),egui::Button::new("Copiar SQL")).clicked(){self.copy_query(ctx,s);ui.close_menu();}
        if ui.add_enabled(!s.query.is_empty(),egui::Button::new("Salvar SQL...")).clicked(){self.request_save(s);ui.close_menu();}
        ui.separator();
        if ui.add_enabled(self.eligible(s,instance)&&s.state=="active"&&!s.query_started.is_empty(),egui::Button::new("Cancelar consulta")).clicked(){self.request_cancel(p.id,instance,s,Action::Cancel);ui.close_menu();}
        if !self.admin{ui.small("Habilite a ação administrativa para cancelar.");}
    }
    fn metrics_bar(&self,ui:&mut egui::Ui,m:&metrics::Metrics){
        ui.group(|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.strong("Métricas PostgreSQL — instância");
                if let Some(t)=m.sampled{ui.small(format!("amostra {:.0}s",t.elapsed().as_secs_f64()));}
                ui.small("Taxas de contadores cumulativos; não são I/O físico.");
            });
            ui.horizontal_wrapped(|ui|{
                let db=m.db.as_ref();
                ui.label(format!("TPS: {}",number(db.map(|r|r[0]+r[1]))));
                ui.label(format!("Commit/s: {}",number(db.map(|r|r[0]))));
                ui.label(format!("Rollback/s: {}",number(db.map(|r|r[1]))));
                let hit=db.and_then(|r|{let total=r[3]+r[4];(total>0.0).then(||100.0*r[3]/total)});
                ui.label(format!("Cache hit: {}",hit.map(|v|format!("{v:.1}%")).unwrap_or_else(||"—".into())));
                ui.label(format!("Temp/s: {}",bytes(db.map(|r|r[5]))));
                ui.label(format!("Deadlocks/s: {}",number(db.map(|r|r[6]))));
            });
            ui.horizontal_wrapped(|ui|{
                if m.version>=160000 {
                    ui.label(format!("READ/s: {}",bytes(m.io.as_ref().map(|r|r[0]))));
                    ui.label(format!("WRITE+EXTEND/s: {}",bytes(m.io.as_ref().map(|r|r[1]))));
                    ui.label(format!("Reads/s: {}",number(m.io.as_ref().map(|r|r[2]))));
                    ui.label(format!("Writes+extends/s: {}",number(m.io.as_ref().map(|r|r[3]))));
                }else{
                    ui.label(format!("Leitura de blocos/s (est.): {}",bytes(m.db.as_ref().map(|r|r[2]))));
                    ui.label("Escrita/s: N/D nesta versão");
                }
                if m.version>=140000{ui.label(format!("WAL gerado/s: {}",bytes(m.wal.as_ref().map(|r|r[0]))));}
                else{ui.label("WAL/s: N/D nesta versão");}
            });
            if m.version>=180000{ui.small("I/O por PID: até 128 consultas ativas, requer visibilidade de estatísticas; — = sem duas amostras válidas.");}
            for e in &m.errors{ui.small(format!("Métrica indisponível: {e}"));}
        });
    }
    fn activity(&mut self,ui:&mut egui::Ui,ctx:&egui::Context,snap:&Arc<Snapshot>,p:&Profile,instance:&str,metrics:Option<&Arc<metrics::Metrics>>){
        let sessions=&snap.sessions;
        let active=sessions.iter().filter(|s|s.state=="active").count();let locks=sessions.iter().filter(|s|s.wait_type=="Lock").count();let idle_tx=sessions.iter().filter(|s|s.state.starts_with("idle in transaction")).count();
        ui.horizontal_wrapped(|ui|{
            ui.strong(format!("Sessões/processos: {}{}",sessions.len(),if snap.truncated{"+"}else{""}));
            ui.colored_label(Color32::from_rgb(70,177,116),format!("Ativas: {active}"));ui.colored_label(Color32::from_rgb(234,85,85),format!("Locks: {locks}"));ui.colored_label(Color32::from_rgb(186,122,225),format!("Idle in TX: {idle_tx}"));
        });
        if snap.truncated{ui.colored_label(Color32::YELLOW,"Amostra limitada a 5.000 processos; contadores parciais.");}
        ui.horizontal_wrapped(|ui|{ui.label("Filtro");ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("PID, usuário, SQL, IP, wait..."));ui.checkbox(&mut self.only_active,"Ativas");ui.checkbox(&mut self.locks_only,"Somente locks");if ui.selectable_label(self.slow_only,"Queries > 1s").clicked(){self.slow_only=!self.slow_only;}});
        ui.horizontal_wrapped(|ui|{
            ui.small("Duração de consultas ativas:");
            for (age,band) in [(2.0,"≥2s"),(5.0,"≥5s"),(10.0,"≥10s")]{
                let example=Session{state:"active".into(),kind:"client backend".into(),query_age:Some(age),..Default::default()};
                ui.label(highlighted(band.into(),duration_color(&example,self.dark)));
            }
            ui.small("Botão direito no PID ou SQL para ações.");
        });
        let show_pid=metrics.is_some_and(|m|m.version>=180000);
        if !show_pid&&self.sort>=11{self.sort=7;self.descending=true;}
        let rows=self.row_cache.visible(snap,metrics,&self.filter,(self.only_active,self.locks_only,self.slow_only),self.sort,self.descending);
        let rate=|s:&Session,i:usize|metrics.and_then(|m|m.pid_rate(s.pid,&s.started)).map(|r|r[i]);
        ui.small(format!("{} linhas visíveis",rows.len()));
        let mut headings=vec!["PID","Banco","Usuário","Aplicação","IP","Estado","Wait event","Consulta (hh:mm:ss)","Transação","Bloqueadores","SQL"];
        let mut widths=vec![62.,95.,85.,100.,100.,95.,130.,150.,82.,92.,300.];
        if show_pid{headings.extend(["READ/s","WRITE/s"]);widths.extend([105.,105.]);}
        let height=(ui.available_height()-if self.selected_session.is_some(){225.0}else{20.0}).max(130.0);
        let mut picked=None;
        egui::ScrollArea::horizontal().id_salt("activity_x").show(ui,|ui|{
            let mut table=TableBuilder::new(ui).striped(true).resizable(true).max_scroll_height(height).min_scrolled_height(100.0);
            for w in widths {table=table.column(Column::initial(w).at_least(45.0).clip(true));}
            table.header(25.0,|mut header|{for (i,h) in headings.iter().enumerate(){header.col(|ui|{let label=if self.sort==i{format!("{} {}",h,if self.descending{"▼"}else{"▲"})}else{h.to_string()};if ui.button(label).clicked(){if self.sort==i{self.descending=!self.descending;}else{self.sort=i;self.descending=matches!(i,7|8|9|11|12);}}});}})
            .body(|body|{body.rows(23.0,rows.len(),|mut row|{
                let s=&sessions[rows[row.index()]];
                let shade=duration_color(s,self.dark);
                row.col(|ui|{
                    ui.push_id((s.pid,&s.started,&s.query_started,&s.state),|ui|{
                    let response=ui.selectable_label(self.selected_session.as_ref().is_some_and(|k|k.0==s.pid&&k.1==s.started),highlighted(s.pid.to_string(),shade));
                    if response.clicked(){picked=Some(s.key());}
                    response.context_menu(|ui|{self.query_menu(ui,ctx,s,p,instance);});
                    });
                });
                for text in [&s.db,&s.user,&s.app,&s.ip]{row.col(|ui|{ui.add(egui::Label::new(text.as_str()).truncate());});}
                row.col(|ui|{ui.add(egui::Label::new(RichText::new(s.status()).color(color(s,self.dark))).truncate());});
                row.col(|ui|{ui.add(egui::Label::new(format!("{} {}",s.wait_type,s.wait)).truncate());});
                row.col(|ui|{ui.label(highlighted(query_duration(s.query_age),shade)).on_hover_text(age(s.query_age));});row.col(|ui|{ui.label(age(s.xact_age));});
                row.col(|ui|{ui.add(egui::Label::new(s.blockers.iter().map(i32::to_string).collect::<Vec<_>>().join(", ")).truncate());});
                row.col(|ui|{
                    ui.push_id((s.pid,&s.started,&s.query_started,&s.state),|ui|{
                    let response=ui.add(egui::Label::new(highlighted(s.query.replace(['\n','\r']," "),shade)).sense(egui::Sense::click()).truncate());
                    if response.clicked(){picked=Some(s.key());}
                    response.context_menu(|ui|{self.query_menu(ui,ctx,s,p,instance);});
                    });
                });
                if show_pid{
                    row.col(|ui|{ui.label(bytes(rate(s,0)));});
                    row.col(|ui|{ui.label(bytes(rate(s,1)));});
                }
            });});
        });
        if let Some(k)=picked{self.selected_session=Some(k);}
        if let Some(key)=self.selected_session.clone(){
            ui.separator();
            if let Some(s)=sessions.iter().find(|s|s.pid==key.0&&s.started==key.1){
                ui.horizontal_wrapped(|ui|{
                    ui.strong(format!("PID {} · {} · {}",s.pid,s.user,s.db));ui.label(format!("Estado: {} | desde {}",s.state,age(s.state_age)));
                    if ui.add_enabled(!s.query.is_empty(),egui::Button::new("Copiar SQL")).clicked(){self.copy_query(ctx,s);}
                    if ui.add_enabled(!s.query.is_empty(),egui::Button::new("Salvar SQL...")).clicked(){self.request_save(s);}
                    if ui.button("Fechar detalhe").clicked(){self.selected_session=None;}
                    let eligible=self.eligible(s,instance);
                    if ui.add_enabled(eligible&&s.state=="active"&&!s.query_started.is_empty(),egui::Button::new("Cancelar consulta")).clicked(){self.request_cancel(p.id,instance,s,Action::Cancel);}
                    if ui.add_enabled(eligible&&p.tls,egui::Button::new("Encerrar sessão")).clicked(){self.request_cancel(p.id,instance,s,Action::Terminate);}
                });
                let edges=model::blocker_chain(sessions,s.pid);if !edges.is_empty(){ui.colored_label(Color32::YELLOW,format!("Cadeia (bloqueador → bloqueado): {}",edges.iter().map(|(a,b)|format!("{a} → {b}")).collect::<Vec<_>>().join("  |  ")));}
                egui::ScrollArea::vertical().id_salt("sql_details").max_height(140.0).show(ui,|ui|{ui.add(egui::Label::new(RichText::new(&s.query).monospace()).wrap());});
                ui.small("SQL limitado a 8.192 caracteres e ao track_activity_query_size do servidor; sessão ociosa mostra a última consulta.");
            }else{ui.label("Sessão selecionada não aparece na amostra atual.");if ui.button("Limpar seleção").clicked(){self.selected_session=None;}}
        }
    }
}
impl eframe::App for App {
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        let result=self.action_result.lock().unwrap().take();if let Some(r)=result{self.action_busy=false;self.message=match r{Ok(s)|Err(s)=>s};}
        egui::TopBottomPanel::top("header").show(ctx,|ui|{ui.horizontal(|ui|{ui.heading("PGActivity-RS");ui.small(concat!("v",env!("CARGO_PKG_VERSION")," · PostgreSQL monitor"));});if !self.message.is_empty(){ui.horizontal_wrapped(|ui|{ui.label(&self.message);if ui.button("×").clicked(){self.message.clear();}});}});
        self.sidebar(ctx);
        egui::CentralPanel::default().show(ctx,|ui|{if let Some(p)=self.selected.and_then(|id|self.profiles.iter().find(|p|p.id==id).cloned()){self.monitor(ui,ctx,&p);}else{ui.heading("Monitoramento PostgreSQL");ui.label("Crie um perfil para iniciar. Nenhum agente ou extensão é necessário.");}});
        self.profile_editor(ctx);self.confirm_window(ctx);self.save_window(ctx);
        if !self.workers.is_empty(){ctx.request_repaint_after(Duration::from_secs(1));}
    }
}
fn main()->eframe::Result<()> {
    let runtime=tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("Tokio runtime");
    let icon=egui::IconData{rgba:include_bytes!(concat!(env!("OUT_DIR"),"/pgactivity.rgba")).to_vec(),width:64,height:64};
    let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_icon(icon).with_inner_size([1400.0,850.0]).with_min_inner_size([850.0,550.0]),..Default::default()};
    eframe::run_native("PGActivity-RS",options,Box::new(move |cc|Ok(Box::new(App::new(runtime,&cc.egui_ctx)))))
}

#[cfg(test)]
mod view_tests {
    use super::*;
    #[test]
    fn query_duration_formats_elapsed_time() {
        for (value, expected) in [
            (0.0, "00:00:00"), (0.9, "00:00:00"), (1.0, "00:00:01"),
            (59.999, "00:00:59"), (60.0, "00:01:00"), (3599.9, "00:59:59"),
            (3600.0, "01:00:00"), (86400.0, "24:00:00"),
            (360000.0, "100:00:00"), (492059.1, "136:40:59"),
            (491445.6, "136:30:45"), (131923.6, "36:38:43"),
            (-1.0, "00:00:00"),
        ] { assert_eq!(query_duration(Some(value)), expected); }
        assert_eq!(query_duration(None), "—");
        assert_eq!(query_duration(Some(f64::NAN)), "—");
        assert_eq!(query_duration(Some(f64::INFINITY)), "—");
    }
    fn snapshot()->Arc<Snapshot>{
        Arc::new(Snapshot{sessions:vec![
            Session{pid:2,state:"idle".into(),kind:"client backend".into(),query:"SELECT x".into(),..Default::default()},
            Session{pid:3,state:"active".into(),kind:"client backend".into(),query:"SELECT y".into(),query_age:Some(3.0),..Default::default()},
            Session{pid:1,state:"active".into(),kind:"client backend".into(),query:"SELECT z".into(),query_age:Some(12.0),..Default::default()},
        ],truncated:false})
    }
    #[test] fn view_cache_reuses_only_matching_inputs(){
        let mut c=RowCache::default();let snap=snapshot();
        let a=c.visible(&snap,None,"",(false,false,false),7,true);
        assert_eq!(&*a,&[2,1,0]);
        let b=c.visible(&snap,None,"",(false,false,false),7,true);
        assert!(Arc::ptr_eq(&a,&b));
        let filtered=c.visible(&snap,None,"SELECT Y",(false,false,true),7,true);
        assert_eq!(&*filtered,&[1]);
        let newer=snapshot();
        let fresh=c.visible(&newer,None,"SELECT Y",(false,false,true),7,true);
        assert!(!Arc::ptr_eq(&filtered,&fresh));
        let sorted=c.visible(&newer,None,"",(false,false,false),0,false);
        assert_eq!(&*sorted,&[2,0,1]);
    }
    #[test] fn view_cache_reacts_to_pid_metric_changes(){
        let mut c=RowCache::default();let snap=snapshot();
        let a=Arc::new(metrics::Metrics::default());let b=Arc::new(metrics::Metrics::default());
        let x=c.visible(&snap,Some(&a),"",(false,false,false),11,true);
        let y=c.visible(&snap,Some(&b),"",(false,false,false),11,true);
        assert!(!Arc::ptr_eq(&x,&y));
    }
}
