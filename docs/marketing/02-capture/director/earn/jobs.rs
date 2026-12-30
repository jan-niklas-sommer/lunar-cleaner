//! Use only visible buttons. Quotes are reviewed on a separate fieldbook row.
//! A requested command never counts as a receipt.
use super::*;
use cozy_menu::{ForestBookIndustry, ForestIndustryCommand as C};
use global_automation::{JobId,RobotActivity,RobotId,RobotKind};
use global_industry_state::IndustryItem;
use global_supply::BuildKind;

fn quote(c:C)->bool {
    matches!(c,C::QuoteStorage|C::QuoteSolar{..}|C::QuoteRobot{..})
}

fn matching(c:C,item:IndustryItem)->bool {
    match (c,item) {
        (C::QuoteStorage,IndustryItem::Building{kind:BuildKind::Speicher,..})=>true,
        (C::QuoteSolar{storage_id},IndustryItem::Building{kind:BuildKind::Solarzelle{speicher},..})=>storage_id==speicher.0,
        (C::QuoteRobot{large},IndustryItem::Robot{kind,..})=>large==(kind==RobotKind::Large),
        _=>false,
    }
}

pub(super) struct Job {
    pub goal:C,
    before:Read,
    rows:usize,
    old:Option<JobId>,
    previous_offer:Option<C>,
    quoted:bool,
    sent:bool,
    closed:Option<bool>,
    elapsed:f64,
    wait:f64,
    hovering:Option<C>,
}

impl Job {
    pub(super) fn open(world:&mut World,r:Read,goal:C)->Option<Self> {
        if !world.resource::<FieldState>().is_hidden() || world.resource::<ForestBookAccess>().busy {return None;}
        let ind=yard::industry(world)?;
        let rows=ind.paid_orders().len();
        let old=match goal {
            C::AssignRobot{robot_id}|C::PauseRobot{robot_id,..}=>ind.robots().robots().get(&RobotId(robot_id))?.job(),
            _=>None,
        };
        println!("EARN INDUSTRY_OPEN goal={goal:?} frame={} sim={:.3} balance={:.8} rows={rows}",r.frame,r.seconds,r.balance);
        world.write_message(ForestBookIntent::Pause);
        Some(Self {goal,before:r,rows,old,previous_offer:None,quoted:false,sent:false,closed:None,elapsed:0.,wait:0.14,hovering:None})
    }

    fn receipt(&self,world:&World,clock:u64,r:Read)->Option<bool>{
        let ind=yard::industry(world)?;
        match self.goal {
            C::AssignRobot{robot_id}|C::PauseRobot{robot_id,..}=>{
                let robot=ind.robots().robots().get(&RobotId(robot_id))?;
                let job=robot.job()?;
                let route=robot.route()?;
                let valid=match self.goal {
                    C::AssignRobot{..}=>Some(job)!=self.old && !route.is_empty(),
                    C::PauseRobot{paused,..}=>Some(job)==self.old && (robot.activity==RobotActivity::Paused)==paused,
                    _=>false,
                };
                if !valid {return None;}
                println!("EARN COMMAND clock={clock} frame={} source={} sim={:.6} command={:?} kind={:?} job={} waypoints={} activity={:?}",
                    r.frame,r.source,r.seconds,self.goal,robot.kind,job.0,route.len(),robot.activity);
                Some(true)
            }
            _=>{
                let rows=ind.paid_orders();
                if rows.len()==self.rows {return None;}
                let last=rows.last()?;
                let debit=r.spent-self.before.spent;
                if rows.len()!=self.rows+1 || !matching(self.goal,last.item)
                    || last.euros<=0. || (last.euros-debit).abs()>1e-6 {
                    println!("EARN BLOCK unexpected_industry_debit clock={clock} goal={:?} change={debit:.8}",self.goal);
                    return Some(false);
                }
                println!("EARN INDUSTRY_PAID clock={clock} frame={} source={} sim={:.6} player={} order={} item={:?} paid={debit:.8} spent={:.8} before={:.8} after={:.8} area_before={:.8} area_after={:.8}",
                    r.frame,r.source,r.seconds,last.order.player,last.order.seq,last.item,r.spent,
                    self.before.balance,r.balance,self.before.area,r.area);
                Some(true)
            }
        }
    }

    // Some(false) is a refusal/timeout with no payment. Any unexplained
    // change in the wallet halts the run in Robots::tick.
    pub(super) fn unexplained(&self,r:Read)->bool { (self.before.spent-r.spent).abs()>1e-7 }

    pub(super) fn tick(&mut self,world:&mut World,clock:u64,r:Read,dt:f64)->Option<bool> {
        self.wait-=dt;
        self.elapsed+=dt;
        if self.wait>0. || world.resource::<ForestBookAccess>().busy {return None;}
        let book=world.resource::<FieldState>();
        let page=book.page;
        let hidden=book.is_hidden();
        if let Some(ok)=self.closed {
            if hidden {return Some(ok);}
            if press(world,if page==Page::Pause {Action::Resume}else{Action::Back}) { self.wait=0.11; }
            return None;
        }
        if self.sent && let Some(ok)=self.receipt(world,clock,r) {
            self.closed=Some(ok);
            self.wait=if quote(self.goal){0.52}else{0.12};
            return None;
        }
        if self.elapsed>if self.sent {3.} else {16.} {
            println!("EARN REFUSED clock={clock} goal={:?} quote={} sent={} page={page:?} hidden={hidden}",self.goal,self.quoted,self.sent);
            self.closed=Some(false);
            return None;
        }
        if self.sent || hidden {return None;}
        if page==Page::Pause || page==Page::Journal {
            if press(world,if page==Page::Pause {Action::Notes}else{Action::Industry}) { self.wait=0.12; }
            return None;
        }
        if page!=Page::Industry {return None;}
        let data=world.get_resource::<ForestBookIndustry>()?;
        let offer=data.options.iter().map(|o|o.command).find(|c|matches!(c,C::ConfirmOffer{..}));
        let wanted=if self.quoted {
            if self.elapsed>2. && (offer.is_none() || offer==self.previous_offer) {
                println!("EARN NO_OFFER clock={clock} goal={:?}",self.goal);
                self.closed=Some(false);
                return None;
            }
            offer.filter(|s|Some(*s)!=self.previous_offer)?
        } else {self.goal};
        let row=data.options.iter().find(|o|o.command==wanted && o.enabled)?;
        let title=row.title.clone();
        if !printed(world,&title) {
            self.hovering=None;
            if press(world,Action::IndustryNext){self.wait=0.08;}
            return None;
        }
        if self.hovering!=Some(wanted) {
            self.hovering=Some(wanted);
            self.wait=if matches!(wanted,C::ConfirmOffer{..}){0.53}else{0.16};
            return None;
        }
        if press(world,Action::IndustryOrder) {
            println!("EARN REQUEST clock={clock} frame={} goal={:?} selected={wanted:?}",r.frame,self.goal);
            if quote(wanted) {self.previous_offer=offer; self.quoted=true;} else {self.sent=true;}
            self.elapsed=0.;
            self.wait=0.12;
            self.hovering=None;
        }
        None
    }
}
