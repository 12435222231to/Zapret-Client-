import {useLayoutEffect,useRef} from 'react'
import {GlassButton,GlassCard} from '@/components/liquid-glass'
import './profiles.css'

const label=(name:string)=>name==='general'?'General':name?.replace(/^general \((.+)\)$/,'$1')
const testIcon=<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d="M2 13h5l3-9 4 16 3-10 2 3h3"/></svg>
const check=<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d="m4 12 5 5 11-11"/></svg>

export function ProfileControl({s,open,start}){
 const canTest=s.pending===-1&&s.state===0&&!s.cfBusy&&!!s.profiles.length
 const hint=s.state===2?'Для теста выключите Zapret':!s.profiles.length?'Выберите папку Zapret':'Стандартный тест всех профилей'
 return <div className="profileControl">
  <div className="profileLabel">Профиль запуска {s.state===2?<span>Для теста выключите Zapret</span>:s.selected&&s.report?.winner===s.selected&&<span>Лучший по тесту</span>}</div>
  <div className="profileActions">
   <button type="button" className="picker" role="combobox" aria-controls="profileList" aria-expanded="false" aria-haspopup="listbox" aria-label={'Профиль запуска '+label(s.selected)} disabled={!s.profiles.length} onClick={open} onKeyDown={e=>{if(e.key==='ArrowDown')open()}}>
    <span>{label(s.selected)||'Нет профилей'}</span>
    <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d="m6 9 6 6 6-6"/></svg>
   </button>
   <div title={hint}><GlassButton id="benchStart" size="lg" className="testButton" material="tinted" icon={testIcon} iconPosition="start" disabled={!canTest} aria-label={'Сделать тест. '+hint} onClick={start}>Сделать тест</GlassButton></div>
  </div>
 </div>
}

function Details({row}){
 if(row?.total==null)return null
 return <span className="measurements">
  <span>HTTP и TLS <b>{row.ok}/{row.total}</b></span>
  <span>Пинг <b>{row.ping}/{row.targets}</b></span>
  {row.ms!=null&&<span>Отклик <b>{row.ms} мс</b></span>}
 </span>
}

export function Profiles({s,choose,close,accent="graphite"}){
 const list=useRef<HTMLDivElement>(null)
 const report=s.report
 const winner=report?.winner
 const writable=s.state===0&&s.pending===-1
 const names=winner&&s.profiles.includes(winner)?[winner,...s.profiles.filter(n=>n!==winner)]:s.profiles
 useLayoutEffect(()=>{
  const el=list.current?.querySelector<HTMLElement>('[aria-selected=true]')||list.current?.querySelector<HTMLElement>('[role=option]')
  el?.focus({preventScroll:true})
  const box=list.current
  if(box&&el){
   const center=el.offsetTop+(el.offsetHeight-box.clientHeight)/2
   // Align whole rows when the list doesn't contain measurement details.
   box.scrollTop=report?center:Math.round(center/el.offsetHeight)*el.offsetHeight
  }
 },[])
 const navigate=e=>{
  const options=Array.from(list.current.querySelectorAll<HTMLElement>('[role=option]'))
  const i=options.indexOf(e.target)
  const next=({ArrowUp:i-1,ArrowDown:i+1,Home:0,End:options.length-1})[e.key]
  if(next!==undefined){e.preventDefault();options[Math.max(0,Math.min(next,options.length-1))]?.focus()}
 }
 return <section className="profilesPage">
  <div className="profileHead">
    <h1>{s.bench?.done?(winner?'Профиль выбран':'Тест завершён'):'Профили запуска'}</h1>
    <p>{!writable?'Чтобы сменить профиль, выключите Zapret.':report?
      !winner?'Нет успешных HTTP-проверок. Выбор сохранён.':
      s.bench?.done?'Лучший результат у '+label(winner)+'. Он выбран для следующего запуска.':
      'Результаты за '+new Date(report.date*1000).toLocaleString('ru-RU',{day:'numeric',month:'long',hour:'2-digit',minute:'2-digit'}):
      'Профилей — '+names.length+'. «Сделать тест» проверит их все.'}</p>
  </div>
  <div className="profileFrame" data-profile-accent={accent}>
   <div id="profileList" ref={list} role="listbox" aria-label="Профили запуска" onKeyDown={navigate}>
    {names.map(name=>{
     const row=report?.rows?.[name], best=name===winner, selected=s.selected===name
     return <button key={name} type="button" role="option" aria-selected={selected} aria-disabled={!writable} tabIndex={selected?0:-1} className={'profileRow '+(best?'best':'')} data-tone={row?.tone} onClick={()=>writable&&choose(name)}>
      {selected&&<GlassCard aria-hidden="true" material="tinted" className="choiceGlass rounded-[19px]"/>}
      <span className="profileName">
       <span className="selectionMark" aria-hidden="true">{selected&&check}</span>
       <strong>{label(name)}</strong>
       {(best||selected)&&<em>{best?'Лучший':'Выбран'}</em>}
      </span>
      {row&&<><span className="assessment"><b>{row.grade}</b>{row.note&&' · '+row.note}</span><Details row={row}/></>}
     </button>
    })}
   </div>
  </div>
  <div className="pageFooter"><GlassButton size="lg" className="startBtn w-full" material="tinted" onClick={close}>Готово</GlassButton></div>
 </section>
}

const wrap=(value:number,n:number)=>((value%n)+n)%n
const slots=9
// Recycle only beyond the feathered edges. Each visible card keeps its DOM
// identity, including the stroke animation, while progress messages arrive.
function ProfileReel({profiles,rows,leader,current,winner,stopping}){
 const frame=useRef<HTMLDivElement>(null)
 const data=useRef({profiles,rows,leader,current,winner,stopping})
 const paint=useRef<()=>void>(()=>{})
 useLayoutEffect(()=>{
  data.current={profiles,rows,leader,current,winner,stopping}
  paint.current()
 })
 useLayoutEffect(()=>{
  const reel=frame.current!
  const cards=Array.from(reel.querySelectorAll<HTMLElement>('.reelCard')).map(el=>({
   el,title:el.querySelector('strong')!,grade:el.querySelector('small')!
  }))
  const reduced=matchMedia('(prefers-reduced-motion: reduce)')
  let position=Math.max(0,profiles.indexOf(current)),previous=performance.now(),raf=0
  let start=0,from=0,destination=0,stopAt=-1
  const born=previous
  const marked=new Set<string>()
  const draw=(now:number)=>{
   cancelAnimationFrame(raf)
   const {profiles,rows,leader,current,winner,stopping}=data.current
   const n=profiles.length
   if(!n)return
   const dt=Math.max(0,Math.min(.06,(now-previous)/1000))
   previous=now
   const still=reduced.matches||n===1
   let landed=false
   if(still){
    position=Math.max(0,profiles.indexOf(winner||current))
    landed=!!winner
   }else if(winner){
    if(!start){
     start=now;from=position
     const ahead=wrap(profiles.indexOf(winner)-from,n)
     // Bring a distant winner into the next offscreen slot, so the final
     // glide never has to flash through the entire catalog in a second.
     destination=ahead<=5?from+ahead:Math.ceil(from+4)
     stopAt=Math.round(destination)
    }
    const p=Math.min(1,(now-start)/1550)
    position=from+(destination-from)*(1-(1-p)**2*(1+.95*p))
    landed=p===1
   }else if(!stopping){
    const t=Math.min(1,(now-born)/1250)
    position+=dt*(1.55+1.15*(1-t))*(1-(1-t)**3)
   }
   const middle=Math.round(position)
   for(let j=middle-4;j<=middle+4;j++){
    const {el,title,grade}=cards[wrap(j,slots)]
    const d=j-position,dist=Math.abs(d)
    const idx=wrap(j,n)
    // Keep outgoing cards unchanged during braking until they leave the frame.
    const name=winner&&j===stopAt ? winner : profiles[idx]
    const row=rows?.[name]
    const picked=landed&&j===middle,top=name===leader
    const bad=row?.tone==='bad'&&!top&&!picked
    const status=picked?'winner':bad?'bad':top?'lead':row?.tone||(name===current?'active':'waiting')
    const caption=picked?'Выбран':top?'Лидер':row?.grade||(name===current?'Проверяем':'В очереди')
    if(el.dataset.name!==name){
     el.dataset.name=name
     title.textContent=label(name)
     title.toggleAttribute("data-long",label(name).length>11)
     el.classList.remove('cut')
    }
    if(el.dataset.status!==status)el.dataset.status=status
    if(grade.textContent!==caption)grade.textContent=caption
    if(bad&&(d<.85||still))marked.add(name)
    el.classList.toggle('cut',bad&&marked.has(name))
    const y=dist*(1-.055*Math.min(4,dist))
    const scale=1-.065*Math.min(4,dist)**1.43
    const opacity=Math.max(0,1-.056*dist*dist)
    el.style.transform='translate3d(0,calc(-50% + var(--step) * '+(d<0?-y:y)+'),0) scale('+scale+')'
    const duplicate=(winner&&name===winner&&stopAt>=0&&j!==stopAt)||(n===1&&j!==middle)
    el.style.opacity=String((duplicate?0:opacity)*(landed&&!picked ? .26 : 1))
   }
   if(reel.dataset.landed!==String(landed))reel.dataset.landed=String(landed)
   if(!still&&!landed&&!stopping)raf=requestAnimationFrame(draw)
  }
  const refresh=()=>draw(performance.now())
  paint.current=refresh
  reduced.addEventListener('change',refresh)
  refresh()
  return ()=>{cancelAnimationFrame(raf);reduced.removeEventListener('change',refresh)}
 },[])
 return <div ref={frame} className="reel" aria-hidden="true">
  <div className="reelLight"/>
  <GlassCard className="reelGlass rounded-full" material="tinted"/>
  <div className="reelTrack">
   {Array.from({length:slots},(_,i)=><div className="reelCard" key={i}>
    <i>
     <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path className="waveMark" d="M2 13h5l3-9 4 16 3-10 2 3h3"/>
      <path className="failMark" d="M6 6l12 12M6 18 18 6"/>
      <path className="passMark" d="m4 12 5 5 11-11"/>
      <path className="warnMark" d="M12 5v9m0 4v.5"/>
     </svg>
    </i>
    <strong/><small/>
   </div>)}
  </div>
  <div className="reelEdge"/>
 </div>
}

export function Testing({s,cancel,showResult}){
 const {phase,index=0,targets,name,checked,done}=s.bench
 const admin=phase==='admin',stopping=phase==='cancel'
 const length=s.profiles.length
 const percent=done?100:Math.min(99,Math.floor(100*(index+(targets?checked/targets:0))/length))
 const rows=done?s.report.rows:s.bench.rows
 const winner=done?s.report.winner:null
 const leader=winner||s.bench.leader
 const last=winner||s.profiles[index-1],prev=rows?.[last]
 const crossed=prev?.tone==='bad'&&last!==leader
 useLayoutEffect(()=>{document.getElementById('benchCancel')?.focus({preventScroll:true})},[])
 return <section className="testPage">
  <div className="profileHead">
   <h1>{done?'Лучший профиль':'Подбор профиля'}</h1>
   <p role="status">{stopping?'Останавливаем тест…':admin?'Подтвердите запуск в Windows':done?'Выбран для следующего запуска':<>Проверяем <b>{label(name)}</b> · {index+1} из {length}</>}</p>
  </div>
  <ProfileReel profiles={s.profiles} rows={rows} current={name} leader={leader} winner={winner} stopping={stopping}/>
  <div className="reelProgress" role="progressbar" aria-label="Проверка всех профилей" aria-valuenow={percent}>
   <div><i style={{transform:'scaleX('+percent/100+')'}}/></div><b>{percent}%</b>
  </div>
  <div className="previousResult">
   {prev?<div key={last+(done?'final':'')} data-tone={prev.tone}>
    <strong className={crossed?'cut':''}>{label(last)}</strong><span>{done?'Выбран':prev.grade}</span>
    {prev.tone==='good'?<Details row={prev}/>:<p className="lastNote" title={prev.note}>{prev.note}</p>}
   </div>:<p>Профили со слабыми результатами будут зачёркнуты.</p>}
  </div>
  <div className="pageFooter"><GlassButton id="benchCancel" size="lg" className={(done?'startBtn':'neutral')+' w-full'} material="tinted" disabled={stopping} onClick={done?showResult:cancel}>{done?'Все результаты':'Отменить тест'}</GlassButton></div>
 </section>
}
