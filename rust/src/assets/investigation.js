const report=document.querySelector("[data-story-result]");
if(report){
 const labels={source_math_checked:"Calculation checked · source observations",context_checked:"Transaction context checked",context_mismatch:"Context mismatch · inspect the checks",unavailable:"Verification unavailable"};
 for(const button of document.querySelectorAll("[data-verify-event]")){
  button.hidden=false;
  button.addEventListener("click",async()=>{
   const output=button.parentElement.querySelector("[data-event-verification]");
   if(!output)return;
   button.disabled=true;output.hidden=false;output.replaceChildren();
   const status=document.createElement("p");status.setAttribute("role","status");status.textContent="Checking this event’s evidence…";output.append(status);
   const params=new URLSearchParams({mint:report.dataset.storyMint,pool:report.dataset.storyPool,endUtc:new Date(Number(report.dataset.storyEnd)*1000).toISOString().slice(0,16),hours:report.dataset.storyHours,network:"solana",eventId:button.dataset.verifyEvent,reportHash:report.dataset.storyHash});
   try{
    const response=await fetch("/v1/stories/verify?"+params,{signal:AbortSignal.timeout(30000),credentials:"same-origin"});
    const body=await response.json();
    if(!response.ok){
     status.textContent=body.error?.message||"Verification could not be completed.";
     if(response.status===409){const reload=document.createElement("button");reload.className="button";reload.type="button";reload.textContent="Reload this report";reload.addEventListener("click",()=>location.reload());output.append(reload);}
     return;
    }
    const data=body.data;
    if(data.eventId!==button.dataset.verifyEvent||data.reportHash!==report.dataset.storyHash)throw new Error("binding");
    status.textContent=labels[data.status]||"Evidence check returned an unknown status.";
    const list=document.createElement("ul");list.className="event-check-list";
    for(const check of data.checks){
     const li=document.createElement("li"),state=document.createElement("strong"),text=document.createElement("span");
     state.textContent=check.field.replaceAll("_"," ")+" · "+check.state;
     text.textContent=check.detail;li.append(state,text);list.append(li);
    }
    output.append(list);
    if(data.transfers.length){
     const details=document.createElement("details"),summary=document.createElement("summary");summary.textContent="Decoded transfers of this mint";details.append(summary);
     for(const transfer of data.transfers){
      const dl=document.createElement("dl");dl.className="story-definitions";
      for(const [name,value] of [["Raw token units",transfer.rawAmount],["Decimals",String(transfer.decimals)],["Source account",transfer.source],["Destination account",transfer.destination],["Token program",transfer.program]]){
       const dt=document.createElement("dt"),dd=document.createElement("dd");dt.textContent=name;dd.textContent=value;dl.append(dt,dd);
      }
      details.append(dl);
     }
     if(data.transfersTruncated){const p=document.createElement("p");p.textContent="Only the first 16 decoded transfers are displayed.";details.append(p);}
     output.append(details);
    }
    for(const limit of data.limitations){const p=document.createElement("p");p.className="soft";p.textContent=limit;output.append(p);}
   }catch{
    status.textContent="The evidence check did not complete. The source report remains available; try again.";
   }finally{button.disabled=false;}
  });
 }
}
