import {useEffect,useState,useLayoutEffect,useRef} from 'react'
import {createRoot} from 'react-dom/client'
import {GlassButton,GlassCard,GlassTabs} from '@/components/liquid-glass'
import {ProfileControl,Profiles,Testing} from './Profiles'
import {Switch} from '@/components/liquid-glass/controls/Switch'
import {RangeSlider} from '@/components/liquid-glass/controls/RangeSlider'
import {ProfileAccentPicker,readProfileAccent} from './ProfileAccent'
import './panel.css'

const host=window.chrome?.webview
const send=(command:string)=>host?.postMessage(command)
const glyphs={cloud:"M7 19a5 5 0 1 1 .3-10A6.5 6.5 0 0 1 20 11a4.2 4.2 0 0 1-2 8H7Z",
 gear:"M10 2h4l.7 2.5 2 .9 2.4-1.1 2.2 3.6-2 1.8v4.6l2 1.8-2.2 3.6-2.4-1.1-2 .9L14 22h-4l-.7-2.5-2-.9-2.4 1.1-2.2-3.6 2-1.8V9.7l-2-1.8 2.2-3.6 2.4 1.1 2-.9z M15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0",
 plane:"M2 11 22 3l-5 18-7-6 7-7-9 6z",
 back:"M20 12H4m7-7-7 7 7 7",
 folder:"M2 7V5q0-2 2-2h5l3 3h8q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7Zm0 2h20",
 start:"M12 2v10 M6.3 5.3a9 9 0 1 0 11.4 0",
 stop:"M9 5h6q4 0 4 4v6q0 4-4 4H9q-4 0-4-4V9q0-4 4-4Z",
 open:"M6 18 18 6M6 6h12v12",
 close:"M6 6l12 12M18 6 6 18", hide:"M5 12h14",
 vpn:"M6 14a6 6 0 1 1 6-6 6 6 0 0 1-6 6Zm5-2 9 9m-4-4 3-3m-6 0 2-2",
 network:"M2 9c5-5 15-5 20 0M5.5 13a10 10 0 0 1 13 0M9 17a5 5 0 0 1 6 0M12 20h.01"
}
function Icon({id}){
 return <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d={glyphs[id]}/></svg>
}
function Dial({on,busy}){
 return <div className={'dial '+(busy?'busy':'')} aria-hidden>
  <svg className="marks" viewBox="0 0 192 192">
   {Array.from({length:96},(_,i)=><path key={i} d={i%8?'M96 6v5':'M96 3v11'} stroke={i%8?'#fff9ed80':'currentColor'} strokeWidth={i%8?1:2} transform={'rotate('+i*3.75+' 96 96)'}/>)}
  </svg>
  <GlassCard className="size-36 rounded-full grid place-items-center" blur={5} tint={.38}>
   <svg width="78" height="82" viewBox="0 0 80 84" fill="none" stroke="currentColor" strokeWidth="3.3" strokeLinejoin="round" strokeLinecap="round">
    <path d="M37 6Q40 4.5 43 6L66 15Q71 17 71 22V37Q71 62 44 77Q40 79 36 77Q9 62 9 37V22Q9 17 14 15Z" fill="currentColor" fillOpacity=".08"/>
    <path d={busy?'M29 41h.1m11 0h.1m11 0h.1':on?'M26 41l10 10 19-21':'M28 41h24'} strokeWidth="4.3"/>
   </svg>
  </GlassCard>
 </div>
}
const tones=[['white','Белый','#ffffff'],['gray','Серый','#383838'],['black','Чёрный','#000000']]
const readBackground=()=>tones.find(([key])=>key===localStorage.getItem('background'))?.[0]??'black'
function FirstRun({s}){
 const zap=s.profiles.length>0, vpn=s.vpnFound
 const file=s.vpn.split('\\').pop()
 const row=(name,kind,path,valid,hint,disabled=false)=><div className="folderChoice">
  <div className="folderLine">
    <h2><Icon id="folder"/>{name}</h2>
    <GlassButton size="sm" material="tinted" className="neutral" disabled={disabled} aria-label={'Выбрать папку '+name} onClick={()=>send(kind)}>{valid?'Изменить':'Выбрать'}</GlassButton>
  </div>
  {valid&&<p className="folderPath">{path}</p>}
  <p className={valid?'found':'missing'}>{valid&&<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d="M3 10l5 5 9-10"/></svg>}{hint}</p>
 </div>
 return <section className="firstRun">
  <div>
   <h1>Папки программ</h1>
   <p className="intro">Проверьте пути к Zapret и VPN. Изменить их можно в настройках.</p>
  </div>
  <div className="choices">
   {row('Zapret','pickZap',s.folder,zap,s.state!==0?'Для смены папки выключите Zapret':zap?'Профилей найдено — '+s.profiles.length:'Нужны файлы general*.bat и bin\\winws2.exe',s.state!==0)}
   {row('VPN','pickVpn',s.vpn.slice(0,s.vpn.lastIndexOf('\\')),vpn,vpn?file:'Выберите папку с EXE-файлом VPN')}
  </div>
  <div className="setupFooter">
   <GlassButton id="finish-setup" size="lg" material="tinted" className="startBtn w-full" disabled={!zap||!vpn} onClick={()=>send('finishSetup')}>Сохранить и продолжить</GlassButton>
   <button className="later" onClick={()=>send('later')}>Настроить позже</button>
  </div>
 </section>
}

function Options({s,alpha,setAlpha,background,setBackground,accent,setAccent}){
 const row=(name,path,cmd,disabled=false)=><div className="prefRow">
  <div><h3>{name}</h3><p title={path}>{disabled?'Для смены папки выключите Zapret':path}</p></div>
  <GlassButton size="md" material="tinted" className="neutral" iconPosition="start" icon={<Icon id="folder"/>} aria-label={'Изменить — '+name} disabled={disabled} onClick={()=>send(cmd)}>Выбрать</GlassButton>
 </div>
 return <section className="settings">
  <h1>Настройки</h1>
  {row('Папка Zapret',s.folder,'pickZap',s.state!==0||s.pending!==-1)}
  {row('Папка VPN',s.vpn.slice(0,s.vpn.lastIndexOf('\\')),'pickVpn')}
  <div className="group">
   <Switch theme={background==="white"?"light":"dark"} color="#6E94A1" labelSide="left" label="Запускать панель при входе" checked={s.startup} onChange={v=>send(v?'startupOn':'startupOff')}/>
   <p>{s.blocked?'Автозапуск отключён в Windows.':'Только панель, без запуска Zapret и VPN.'}</p>
   <button className="system" onClick={()=>send('startupSettings')}>Автозагрузка Windows <Icon id="open"/></button>
  </div>
  <div className="group">
   <h2>Оформление</h2>
   <fieldset className="swatches">
    <legend>Цвет фона</legend>
    {tones.map(([key,label,hex])=><label key={key}>
     <input type="radio" name="background" value={key} checked={background===key} onChange={()=>setBackground(key)}/>
     <i style={{background:hex}} aria-hidden/>{label}
    </label>)}
   </fieldset>
   <ProfileAccentPicker value={accent} onChange={setAccent}/>
   <div className="slider">
    <RangeSlider label="Прозрачность кнопок" color={background==="white"?"#36788f":"#97C7D6"} theme={background==="white"?"light":"dark"} step={1} min={0} max={40} value={alpha} showValue={false} onChange={setAlpha}/>
    <output>{alpha}%</output>
   </div>
  </div>
 </section>
}
const initial={folder:'',vpn:'',vpnName:'INCY',version:'',startup:false,blocked:false,state:1,pending:-1,profiles:[],selected:'',error:''}
const modes=[{value:'warp',label:'Трафик и DNS (UDP)'},{value:'doh',label:'Только DNS (HTTPS)'}]
function Cloud({s,background}){
 const mode=modes.some(m=>m.value===s.cfMode)?s.cfMode:null
 return <section className="cloud" data-health={s.cfTone} aria-label="Cloudflare One">
  <div className="cloudTitle">
   <div className="vpn-name"><Icon id="cloud"/><strong>Cloudflare <span>One</span></strong></div>
   <span role="status" className="health">{s.cfStatus}</span>
   <Switch theme={background==="white"?"light":"dark"} color="#6E94A1" size="sm" label="Cloudflare One" checked={!!s.cfActive} disabled={!s.cfAvailable||s.cfBusy} onChange={v=>send(v?'cf:on':'cf:off')}/>
  </div>
  {s.cfNote&&<p className="healthNote" role="status">{s.cfNote}</p>}
  <div className="modes" inert={!s.cfAvailable||s.cfBusy||!s.cfAllowed}>
   <GlassTabs aria-label="Режим Cloudflare One" size="lg" className="w-full" highlightClassName="bg-[#46616c]" options={modes} value={mode} onValueChange={v=>{if(v!==mode)send('cf:'+v)}}/>
  </div>
  {s.cfAvailable&&!s.cfAllowed&&<p>Выбор режима ограничен в Cloudflare One.</p>}
 </section>
}
function DiscordCache(){
 const [result,setResult]=useState<any>(null)
 const dialog=useRef<HTMLDialogElement>(null)
 const started=useRef(0)
 const phase=result?.stage
 const cacheLabel=phase==='done'?'✓  Кэш очищен':'Кэш Discord'
 function begin(){
   if(result)return
   started.current=performance.now()
   setResult({stage:'busy'})
   send('discord:clear')
 }
 useEffect(()=>{
   let timer
   function reply(e){
    const r=e.data?.discordCache
    if(!r)return
    if(r.stage==='done')timer=setTimeout(()=>setResult(r),Math.max(0,1980-performance.now()+started.current))
    else setResult(r)
   }
   host?.addEventListener('message',reply)
   return ()=>{clearTimeout(timer);host?.removeEventListener('message',reply)}
 },[])
 useLayoutEffect(()=>{
   if(!result)return
   if(!dialog.current?.open)dialog.current?.showModal()
   if(phase!=='busy'){
    const timer=setTimeout(()=>setResult(null),phase==='done'&&!result.restart?1550:4200)
    return ()=>clearTimeout(timer)
   }
 },[result])
 const size=(n:number)=>new Intl.NumberFormat('ru-RU',{maximumFractionDigits:2}).format(n>=1048576?n/1048576:n>=1024?n/1024:n)+(n>=1048576?' МБ':n>=1024?' КБ':' Б')
 return <>
 <GlassButton className="startBtn discordBtn" size="lg" material="tinted" title="Очистить кэш Discord. Активный звонок прервётся" aria-label="Очистить кэш Discord. Активный звонок прервётся" onClick={begin}>
 <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round"><path d="M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7"/></svg>
 </GlassButton>
 {result&&<dialog ref={dialog} className="cacheBox" aria-label="Очистка кэша Discord" onCancel={e=>{e.preventDefault();if(phase!=='busy')setResult(null)}}>
 <strong>Очистка кэша Discord</strong>
 <div role="status">
 {phase==='closeFailed'?<p>Не удалось закрыть Discord. Кэш не изменён.</p>:
 phase==='failed'?<p>Не удалось завершить очистку. Проверь доступ к папкам Discord.</p>:
 <><div className={'cacheBar '+phase}>
 <span>{cacheLabel}</span>
 <span aria-hidden="true" className="cacheFill">{cacheLabel}</span></div>
 <small>{phase==='busy'?'Идёт очистка…':result.bytes?'Освобождено '+size(result.bytes):'Кэш уже пуст'}</small></>}
 {result.restart&&<p>Запусти Discord вручную.</p>}
 </div>
 </dialog>}
 </>
}
function App(){
 const [s,set]=useState(initial)
 const [settings,show]=useState(false)
 const [picking,pick]=useState(false)
 const [rolling,roll]=useState(false)
 const finishing=rolling&&s.bench?.done&&!!s.report?.winner
 const testing=s.bench?.active||finishing, viewing=picking||s.bench?.done
 useEffect(()=>{
  if(!finishing)return
  const timer=setTimeout(()=>roll(false),matchMedia('(prefers-reduced-motion: reduce)').matches?900:2900)
  return ()=>clearTimeout(timer)
 },[finishing])
 const pendingTest=useRef<null|((()=>void)&{active?:boolean})>(null)
 const startTest=()=>new Promise<void>(resolve=>{
  pendingTest.current=resolve
  send('bench:start')
 })
 const back=()=>{
  if(testing)return
  if(viewing){
   pick(false)
   if(s.bench?.done)send('bench:close')

  }
  show(false)
 }
 const returnFocus=useRef(false)
 useLayoutEffect(()=>{
  if(viewing||testing){returnFocus.current=true}
  else if(returnFocus.current){
   returnFocus.current=false
   document.querySelector<HTMLElement>('.picker')?.focus({preventScroll:true})
  }
 },[viewing,testing])
 const [alpha,setAlpha]=useState(()=>Number(localStorage.getItem('alpha')??6))
 const [background,setBackground]=useState(readBackground)
 const [accent,setAccent]=useState(readProfileAccent)
 useLayoutEffect(()=>{localStorage.setItem('profileAccent',accent)},[accent])
 useEffect(()=>{localStorage.setItem('alpha',String(alpha))},[alpha])
 useLayoutEffect(()=>{
  document.documentElement.dataset.background=background
  document.documentElement.classList.toggle('dark',background!=='white')
  localStorage.setItem('background',background)
 },[background])
 useEffect(()=>{
  const onKey=e=>{if(e.key==='Escape')back()}
  window.addEventListener('keydown',onKey)
  return ()=>window.removeEventListener('keydown',onKey)
 },[testing,viewing,s.bench?.done])
 useEffect(()=>{
  const update=e=>{if(e.data?.discordCache)return;if(e.data==='open-settings'||e.data==='open-panel')show(e.data==='open-settings');else {
    set(e.data)
    if(e.data.bench?.active)roll(true)
    else if(!e.data.bench?.done||!e.data.report?.winner)roll(false)
    if(e.data.bench?.active||e.data.bench?.done){pick(false);show(false)}
    if(!e.data.bench?.active&&(e.data.bench?.done||e.data.error||pendingTest.current?.active)){
     pendingTest.current?.();pendingTest.current=null
    }else if(e.data.bench?.active&&pendingTest.current)pendingTest.current.active=true
   }}
  host?.addEventListener('message',update)
  send('ready')
  return ()=>host?.removeEventListener('message',update)
 },[])
 const on=s.state===2,busy=s.pending!==-1, unknown=s.state===1
 const status=busy?(s.pending===2?'Запуск…':'Остановка…'):unknown?(s.profiles.length?'Статус неизвестен':'Проверка…'):on?'Включён':'Выключен'

 return <div style={{'--density':(100-alpha)+'%'}} className={'shell '+(on?'on':'off')+(settings?' editing':'')}>
  
  
  <header>
   <div className="drag" onMouseDown={e=>{if(e.button===0)send('drag')}}>
    <strong className="ts-title">Zapret</strong><span>{s.version}</span>
   </div>
   {s.firstRun===false&&!testing&&<button id="options" onAnimationEnd={e=>e.currentTarget.classList.remove("pulse")} aria-label={settings||viewing?'Назад':'Настройки'} title={settings||viewing?'Назад':'Настройки'} onClick={e=>{e.currentTarget.classList.add("pulse");if(viewing)back();else show(!settings);if(s.error)send('dismiss')}}><Icon id={settings||viewing?'back':'gear'}/>{settings||viewing?'Назад':'Настройки'}</button>}
   <button aria-label="Свернуть в трей" title="Свернуть в трей" onClick={()=>send('min')}><Icon id="hide"/></button>
   <button id="close-to-tray" aria-label="Скрыть в трей" title="Скрыть в трей. Для выхода откройте меню значка." onClick={()=>send('close')}><Icon id="close"/></button>
  </header>
  {s.firstRun===undefined?null:s.firstRun?<FirstRun s={s}/>:testing?<Testing s={s} showResult={()=>roll(false)} cancel={()=>send('bench:cancel')}/>:viewing?<Profiles accent={accent} s={s} close={back} choose={name=>{send('profile:'+name);back()}}/>:settings?<Options {...{s,alpha,setAlpha,background,setBackground,accent,setAccent}}/>:<><section className="hero">
   <Dial on={on} busy={busy}/>
   <h1 role="status">{status}</h1>
  </section>
  <div className="tools">
   <div className="actions"><DiscordCache/>
    <GlassButton size="lg" icon={<Icon id="start"/>} iconPosition="start" material="tinted" className={on?'neutral':'startBtn'} disabled={busy||unknown||on||!s.selected} onClick={()=>send('start')}>Включить</GlassButton>
    <GlassButton size="lg" icon={<Icon id="stop"/>} iconPosition="start" material="tinted" className={on?'stopBtn':'neutral'} disabled={busy||!on} onClick={()=>send('stop')}>Выключить</GlassButton>
   </div>
   <ProfileControl s={s} open={()=>pick(true)} start={startTest}/>
   <Cloud s={s} background={background}/>
   <div className="vpn telegram">
    <div className="vpn-name"><Icon id="plane"/><div><strong>TG WS <span>Proxy</span></strong>
     <small role="status">{{off:'Выключен',starting:'Запуск…',stopping:'Остановка…',on:'127.0.0.1:'+s.tgPort}[s.tgState]}</small></div></div>
    <GlassButton size="md" material="tinted" className="neutral" disabled={s.tgState==='stopping'} onClick={()=>send(s.tgState==='off'?'tg:on':'tg:off')}>{s.tgState==='off'?'Включить':'Выключить'}</GlassButton>
   </div>
   <div className="vpn">
    <div className="vpn-name"><Icon id="network"/><strong>{s.vpnName} <span>VPN</span></strong></div>
    <GlassButton size="md" icon={<Icon id="open"/>} material="tinted" className="neutral" aria-label={'Открыть '+s.vpnName} onClick={()=>send('vpn')}>Открыть</GlassButton>
   </div>
  </div>
  </>}
  {s.error&&<div role="alert">{s.error}<button aria-label="Скрыть сообщение" onClick={()=>send('dismiss')}><Icon id="close"/></button></div>}
 </div>
}
createRoot(document.getElementById('root')!).render(<App/>)

