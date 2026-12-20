const accents=[
 ['graphite','Графит'],
 ['silver','Серебро'],
 ['plum','Дымчатая слива'],
] as const

export type ProfileAccent=typeof accents[number][0]

export function readProfileAccent():ProfileAccent{
 const saved=localStorage.getItem('profileAccent')
 return accents.find(([id])=>id===saved)?.[0]??'graphite'
}

export function ProfileAccentPicker({value,onChange}:{value:ProfileAccent,onChange:(id:ProfileAccent)=>void}){
 return <fieldset className="accentSelector">
  <legend>Акцентный цвет списка</legend>
  <div className="accentGroup">
   {accents.map(([id,name])=>
    <label key={id} className="accentChoice" data-profile-accent={id}>
     <input type="radio" name="profileAccent" value={id} checked={value===id} onChange={()=>onChange(id)}/>
     <span className="accentDot" aria-hidden="true">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.7" strokeLinecap="round" strokeLinejoin="round"><path d="m4 12 5 5 11-11"/></svg>
     </span>
     {name}
    </label>
   )}
  </div>
 </fieldset>
}
