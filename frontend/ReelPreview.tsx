// Standalone visual example. Does not connect to the native host.
import {useState,useEffect} from 'react'
import {createRoot} from 'react-dom/client'
import {ProfileAccentPicker} from './src/ProfileAccent'
import {Testing,Profiles} from './src/Profiles'
const profiles=Array.from({length:14},(_,i)=>'general (ALT'+(i+1)+')')
const winner=profiles[9]
const samples=profiles.map((name,i)=>{
 const ok=[22,0,9,33,28,12,35,3,14,36,32,8,31,20][i]
 const tone=ok<18?'bad':ok===36?'good':'warn'
 const grade=ok===0?'Очень плохо':ok<18?'Плохо':ok===36?'Отлично':'Есть проблемы'
 const note=ok===0?'Ни один HTTP-запрос не прошёл':ok===36?'Все доступные проверки HTTP и TLS пройдены':ok<18?'Не удалось загрузить аватар Discord':'Превью YouTube загружается долго (2,1 с)'
 return [name,{grade,note,tone,ok,total:36,ping:ok?13:0,targets:16,ms:ok?110+i*8:null}]
})
const report={rows:Object.fromEntries(samples),winner,date:Date.now()/1000}
function Demo(){
 const [step,set]=useState(-1)
 const [accent,changeAccent]=useState<'graphite'|'silver'|'plum'>('graphite')
 const [selected,choose]=useState(profiles[4])
 const [iteration,replay]=useState(0)
 const [light,toggle]=useState(false)
 const restart=()=>{set(0);replay(v=>v+1)}
 const total=profiles.length*8
 const done=step>=total,results=step>total
 useEffect(()=>{
  document.documentElement.dataset.background=light?'white':'black'
  document.documentElement.classList.toggle('dark',!light)
 },[light])
 useEffect(()=>{
  if(results||step<0)return
  const timer=setTimeout(()=>set(t=>t+1),done?2900:155)
  return ()=>clearTimeout(timer)
 },[step,iteration])
 const index=Math.floor(step/8)
 const tested=samples.slice(0,index)
 const leader=tested.filter(([,row])=>row.ok>0).sort((a,b)=>b[1].ok-a[1].ok)[0]?.[0]
 const bench=done?{done:true}:{phase:'measure',index,targets:16,checked:(step%8)*2,rows:Object.fromEntries(tested),leader,name:profiles[index]}
 const s={profiles,bench,report,selected:winner,state:0,pending:-1}
 return <div className="shell" style={{'--density':'94%'}}>
  <header><div className="drag"><strong>Zapret</strong><span>Демо</span></div>
   <button id="options" onClick={()=>toggle(!light)}>{light?'Тёмная тема':'Светлая тема'}</button>
   <button aria-label="Запустить демо теста" title="Запустить демо теста" onClick={restart}>↻</button>
  </header>
  {(step<0||results)&&<div style={{padding:'0 24px 6px'}}><ProfileAccentPicker value={accent} onChange={changeAccent}/></div>}
  {step<0?<Profiles accent={accent} s={{profiles,selected,state:0,pending:-1}} choose={choose} close={restart}/>:results?<Profiles accent={accent} s={s} choose={name=>{choose(name);set(-1)}} close={()=>{choose(winner);set(-1)}}/>:<Testing key={iteration} s={s} cancel={()=>set(-1)} showResult={()=>set(total+1)}/>}
 </div>
}
createRoot(document.getElementById('root')!).render(<Demo/>)
