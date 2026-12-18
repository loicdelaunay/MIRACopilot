//! Called by cargo test and by the local MCP. GPUI test windows are offscreen.
use super::{Page, Panel};
use gpui_kit::{AppContext, TestAppContext, base::Root, px, size, test::TestWindowExt};
use mira_protocol::{Progress, Signal};
use serde_json::{Value, json};

#[gpui_kit::test]
fn dashboard(cx: &mut TestAppContext) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    cx.update(gpui_kit::init);
    let mut panel = None;
    let handle = cx.open_window(size(px(1220.), px(840.)), |window, cx| {
        let view = cx.new(|cx| Panel::new(rt.handle().clone(), window, cx));
        panel = Some(view.clone());
        Root::new(view, window, cx)
    });
    let panel = panel.unwrap();
    let custom = std::env::var("MIRA_TEST_STEPS").ok();
    let steps: Vec<String> = serde_json::from_str(custom.as_deref().unwrap_or(
        r#"["squad","share","cancel","share","confirm","me","stop","squad","sos","orders","orion","regroup","send","ack","finish","settings","register","login","me"]"#,
    ))
    .unwrap();
    cx.update_window(handle.into(),|_,window,cx|{
        window.render_frame(cx);
        assert!(window.find("Mon état").visible());
        let mut history:Vec<Value>=Vec::new();
        for step in &steps{
            match step.as_str(){
                "share"=>window.click("share",cx),
                "cancel"=>window.click("cancel-share",cx),
                "confirm"=>window.click("confirm-share",cx),
                "stop"=>window.click("stop-live",cx),
                "me"=>window.click("Mon état",cx),
                "squad"=>window.click("Escouade",cx),
                "orders"=>window.click("Ordres",cx),
                "settings"=>window.click("settings",cx),
                "register"=>window.click("register-mode",cx),
                "login"=>window.click("login-mode",cx),
                "ready"=>window.click("Prêt",cx),
                "sos"=>window.click("SOS",cx),
                "support"=>window.click("Besoin de renfort",cx),
                "orion"=>window.click(("target",1usize),cx),
                "all"=>window.click("target-all",cx),
                "regroup"=>window.click(("preset",0usize),cx),
                "send"=>window.click("send",cx),
                "ack"|"finish"=>{
                    let s=panel.read(cx).shared.squad.as_ref().unwrap();
                    let order=s.member("Vega").unwrap().order.as_ref().unwrap();
                    assert_eq!(order.progress,if step=="ack"{Progress::Sent}else{Progress::Accepted});
                    window.click(("ack",order.id as usize),cx)
                }
                _=>panic!("Unknown test step"),
            }
            let p=panel.read(cx);
            let s=p.shared.squad.as_ref().unwrap();
            let me=s.member("Vega").unwrap();
            match step.as_str(){
                "share"|"cancel"|"stop"=>{assert!(!p.sharing);assert!(me.telemetry.is_none());}
                "confirm"=>{
                    assert!(p.sharing);
                    let t=me.telemetry.as_ref().unwrap();
                    assert_eq!(t.ship.as_deref(),Some("Anvil Arrow"));
                    assert_eq!((t.oxygen,t.hull,t.shields),(Some(99),Some(100),Some(87)));
                }
                "me"=>assert_eq!(p.page,Page::Me),
                "squad"=>assert_eq!(p.page,Page::Squad),
                "orders"=>assert_eq!(p.page,Page::Orders),
                "settings"=>assert_eq!(p.page,Page::Settings),
                "register"=>{assert!(p.register);assert_eq!(p.url.read(cx).value().as_ref(),"wss://loicdelaunay.com/miracopilot/ws");}
                "login"=>assert!(!p.register),
                "sos"=>assert_eq!(me.signal,Signal::Sos),
                "ready"=>assert_eq!(me.signal,Signal::Ready),
                "support"=>assert_eq!(me.signal,Signal::Support),
                "orion"=>assert_eq!(p.target.as_deref(),Some("Orion")),
                "regroup"=>assert_eq!(p.directive.read(cx).value().as_ref(),"Se regrouper"),
                "ack"=>assert_eq!(me.order.as_ref().unwrap().progress,Progress::Accepted),
                "finish"=>assert_eq!(me.order.as_ref().unwrap().progress,Progress::Done),
                "send" if p.error.is_empty()=>assert_eq!(s.member("Orion").unwrap().order.as_ref().unwrap().text,"Se regrouper"),
                _=>{}
            }
            history.push(json!({"step":step,"page":format!("{:?}",p.page),"status":me.signal,"sharing":p.sharing,"telemetry":me.telemetry,"error":p.error,"order":me.order}));
        }
        let p=panel.read(cx);
        if custom.is_none(){assert!(p.error.is_empty());}
        println!("MIRA_RESULT={}",json!({"steps":history,"squad":p.shared.squad}));
    }).unwrap();
}
