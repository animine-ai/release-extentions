use alloc::{string::{String,ToString},vec,vec::Vec};
use arex_sdk::*;
use bounded::{decode,encode};
use crate::{error,identity,page,route,html::Document,Result};
fn diagnostic(code:&str)->ObservationDiagnosticV1{ObservationDiagnosticV1{code:code.into(),message:code.into()}}
/// Names the rows a page could not give an observation for, so a partial report says which ones. The host only shows it.
fn skipped_rows(code:&str,rows:&[String])->ObservationDiagnosticV1{
    // No core::fmt here: formatting pulls in function-pointer calls, a table and an element segment, which the host's frozen
    // module profile refuses.
    let mut message=String::from(code);let mut used=message.chars().count();
    for(i,row)in rows.iter().enumerate(){
        let row=row.strip_prefix("/anime/").unwrap_or(row);let separator=if i==0{": "}else{" "};
        let width=separator.chars().count()+row.chars().count();
        if used+width>240{message.push_str(" …");break;}
        message.push_str(separator);message.push_str(row);used+=width;
    }
    ObservationDiagnosticV1{code:code.into(),message}
}
fn notice_tracks(line:&str)->Result<Vec<ObservationTrack>>{
    let low=line.to_ascii_lowercase().replace('[',"(").replace(']',")");let combined=low.contains("(sub+dub)")||low.contains("(dub+sub)");
    let sub=low.contains("(sub)");let dub=low.contains("(dub)");
    if (sub&&dub)||(combined&&(sub||dub)){return Err(());}
    Ok(if combined{vec![ObservationTrack::DE_SUB,ObservationTrack::DE_DUB]}else if sub{vec![ObservationTrack::DE_SUB]}else if dub{vec![ObservationTrack::DE_DUB]}else{vec![]})
}
fn notice_title(title:&str)->&str{
    let lower=title.to_ascii_lowercase();
    for suffix in ["[sub]","[dub]","(sub)","(dub)","[sub+dub]","[dub+sub]","(sub+dub)","(dub+sub)"]{
        if lower.ends_with(suffix){return title[..title.len()-suffix.len()].trim();}
    }title
}
fn context(c:&ExtensionContextV1)->bool{
    identity(&c.extension_id,&c.provider_id)&&!c.source_roles.is_empty()&&
        !c.source_roles.iter().enumerate().any(|(i,r)|c.source_roles.iter().take(i).any(|v|v==r))&&
        !c.targets.iter().enumerate().any(|(i,t)|c.targets.iter().take(i).any(|v|v.target_token==t.target_token))
}
fn target_url(t:&ExtensionTargetV1)->Option<String>{
    if t.installment.kind!=ObservationInstallmentKind::EPISODE||t.track==ObservationTrack::UNKNOWN{return None;}
    let _source_season=t.source_season?;let navigation_season=t.navigation_season?;
    let number=t.installment.number.as_deref()?;let constructed=route::exact(&t.provider_series_key,navigation_season,number)?;
    if let Some(hint)=&t.provider_url{if route::url(hint)?!=constructed{return None;}}
    Some(constructed)
}
pub(crate) fn release_plan(c:&ExtensionContextV1)->Result<Vec<RequestSpec>>{
    if !context(c){return Err(());}let mut out=vec![];
    for role in &c.source_roles{
        let(id,url)=match role{SourceRole::CALENDAR=>("calendar",route::CALENDAR),SourceRole::RECENT=>("recent",route::RECENT),SourceRole::POSTPONEMENT=>("postponement",route::POSTPONEMENT),SourceRole::DIRECT=>continue};
        out.push(RequestSpec{request_id:id.into(),source_role:role.clone(),url:url.into(),method:ExtensionMethod::GET,target_token:None});
    }
    if c.source_roles.contains(&SourceRole::DIRECT){for(i,t)in c.targets.iter().enumerate(){
        if out.iter().filter(|r|r.source_role==SourceRole::DIRECT).count()==4{break;}
        if let Some(url)=target_url(t){
            out.push(RequestSpec{request_id:route::join(&["direct-",&i.to_string()]),source_role:SourceRole::DIRECT,url,method:ExtensionMethod::GET,target_token:Some(t.target_token.clone())});
        }
    }}Ok(out)
}
pub fn plan(bytes:&[u8])->Vec<u8>{
    let Ok(i)=decode::<PlanInputV1>(bytes,256*1024)else{return error();};let Ok(requests)=release_plan(&i.context)else{return error();};
    let _=abi::diagnostic_text("de.aniworld release plan");encode(&PlanOutputV1{schema_version:1,requests},65536).unwrap_or_else(|_|error())
}
fn observation(c:&ExtensionContextV1,r:&ResponseEnvelope,key:Option<String>,title:String,source_season:Option<i32>,navigation_season:Option<i32>,number:Option<String>,track:ObservationTrack)->ProviderObservationV1{
    ProviderObservationV1{schema_version:1,extension_id:c.extension_id.clone(),provider_id:c.provider_id.clone(),request_id:r.request_id.clone(),source_role:r.source_role.clone(),provider_series_key:key,raw_title:title,source_season,navigation_season,installment:InstallmentV1{kind:if number.is_some(){ObservationInstallmentKind::EPISODE}else{ObservationInstallmentKind::UNKNOWN},number},track,
        claim_kind:match r.source_role{SourceRole::CALENDAR=>ObservationClaimKind::FORECAST,SourceRole::RECENT=>ObservationClaimKind::RELEASE_LISTING,SourceRole::POSTPONEMENT=>ObservationClaimKind::CORRECTION,SourceRole::DIRECT=>ObservationClaimKind::DIRECT_AVAILABILITY},source_date_text:None,source_time_text:None,source_raw_text:None,parsed_timestamp:None,approximate:false,schedule_marker:ObservationScheduleMarker::NONE,correction_marker:None,source_url:r.final_url.clone().unwrap_or_default(),source_hash:r.source_hash.clone().unwrap_or_default(),diagnostics:vec![]}
}
fn heading(d:&Document,text:&str)->Result<()>{let h=d.unique(1..d.nodes.len(),|n|n.tag=="h1")?;if d.text(h,256)?!=text{return Err(());}Ok(())}
fn push_unique(out:&mut Vec<ProviderObservationV1>,hashes:&mut Vec<u64>,o:ProviderObservationV1)->Result<()>{
    // This hash is only an equality prefilter. A collision still requires full DTO
    // equality, so no observation, language track or correction can be lost to it.
    let mut h=14695981039346656037u64;
    for s in [o.provider_series_key.as_deref().unwrap_or(""),o.installment.number.as_deref().unwrap_or("")]{for b in s.bytes(){h=(h^(b as u64)).wrapping_mul(1099511628211);}h=h.wrapping_mul(1099511628211);}
    h^=(o.source_season.unwrap_or(0) as u64)<<8;h^=o.track.clone() as u64;
    if hashes.iter().zip(out.iter()).any(|(v,p)|*v==h&&p==&o){return Ok(());}
    if out.len()>=512{return Err(());}hashes.push(h);out.push(o);Ok(())
}
/// The coordinates a calendar row names: "S01E05" for an episode, and for a film either "Film 2" or season 0 ("S00E02"),
/// which is where AniWorld keeps its films. A film has no source season, like the films of the recent list.
fn calendar_coordinates(label:&str)->Option<(i32,String,bool)>{
    let mut words=label.split_whitespace();let first=words.next()?;
    if let Some((season,number))=route::label(first){return Some((season,number,false));}
    if let Some(number)=route::film_label(first){return Some((0,number,true));}
    if let Some(rest)=first.strip_prefix('S'){
        if let Some((season,number))=rest.split_once('E'){
            if !season.is_empty()&&season.bytes().all(|b|b==b'0'){if let Some(number)=route::integer(number,9999){return Some((0,number.to_string(),true));}}
        }
    }
    let second=words.next()?;let number=route::film_label(&route::join(&[first," ",second]))?;Some((0,number,true))
}
/// Legacy calendar grammar. Since the December 2026 redesign the calendar page renders
/// its schedule client-side from `/api/calendar`, so the live page no longer carries
/// these sections and fails closed here (its heading is `Anime-Kalender`).
fn calendar(c:&ExtensionContextV1,r:&ResponseEnvelope,d:&Document)->Result<(Vec<ProviderObservationV1>,bool,Vec<String>)>{
    heading(d,"Animekalender")?;
    let mut out=vec![];let mut hashes=vec![];let mut rows=0;let mut partial=false;let mut skipped:Vec<String>=vec![];
    // A calendar day heading is shared by its episode links. Cache the validated
    // date, including a failed validation, so every row keeps the same outcome.
    let mut day_dates:Vec<(usize,Option<String>)>=vec![];
    let mut track_cache=page::TrackCache::new();
    for a in d.descendants(0){
        if d.nodes[a].tag!="a"{continue;}let Some(href)=d.nodes[a].attr("href")else{continue;};
        if !(href.starts_with("/anime/")||href.starts_with("https://aniworld.to/anime/")){continue;}
        let Some(section)=d.nearest_class(a,"calendarList")else{continue;};
        rows+=1;if rows>512{return Err(());}
        let parsed=(||->Result<Vec<ProviderObservationV1>>{
            let route=route::parse(href).ok_or(())?;
            let title_node=d.unique(d.descendants(a),|n|n.tag=="h3"&&n.class("seriesTitle"))?;
            let title=d.text(title_node,1024)?;
            let small=d.descendants(a).find(|i|d.nodes[*i].tag=="small").ok_or(())?;
            let label=d.raw_text(small,256)?;let(source_season,source_episode,is_film)=calendar_coordinates(&label).ok_or(())?;
            if route.episode.as_ref().is_some_and(|number|number!=&source_episode){return Err(());}
            let number=source_episode;
            // Calendar series links prove no navigation season. Preserve the explicit
            // source label without assuming split/cour coordinates are interchangeable.
            let navigation_season=route.season;
            let index=if let Some(index)=day_dates.iter().position(|(n,_)|*n==section){index}
                else{let date=(||{let h=d.unique(d.descendants(section),|n|n.tag=="h3"&&!n.class("seriesTitle")).ok()?;route::date(&d.text(h,128).ok()?)})();day_dates.push((section,date));day_dates.len()-1};
            let date=day_dates[index].1.as_deref().ok_or(())?;
            let small=d.descendants(a).filter(|i|d.nodes[*i].tag=="small").nth(1).ok_or(())?;let text=d.text(small,256)?;
            let(time,approximate)=(route::time(&text).ok_or(())?,text.contains('~'));
            let mut facts=vec![];for track in page::tracks_cached(d,a,&mut track_cache)?{
                let mut o=observation(c,r,Some(route.key.clone()),title.clone(),if is_film{None}else{Some(source_season)},navigation_season,Some(number.clone()),track);
                if is_film{o.installment.kind=ObservationInstallmentKind::FILM;}
                o.source_date_text=Some(date.to_string());o.source_time_text=Some(time.clone());o.approximate=approximate;facts.push(o);
            }Ok(facts)
        })();
        match parsed{Ok(facts)=>for o in facts{push_unique(&mut out,&mut hashes,o)?;},Err(())=>{
            partial=true;
            // The row's own label is named next to its link: the report then says which shape the page used.
            let label:String=d.descendants(a).find(|i|d.nodes[*i].tag=="small").and_then(|i|d.raw_text(i,256).ok())
                .map(|t|t.split_whitespace().next().unwrap_or("").chars().filter(|c|c.is_ascii_alphanumeric()).take(12).collect()).unwrap_or_default();
            let shown=if label.is_empty(){href.to_string()}else{route::join(&[href,"(",&label,")"])};
            if skipped.len()<8&&!skipped.iter().any(|v|*v==shown){skipped.push(shown);}
        }}
    }
    Ok((out,partial,skipped))
}
/// Recent listing since the December 2026 redesign: one `table.new-episodes-table`
/// whose columns are fixed by its header; each `tbody tr[data-kind]` is one release.
const RECENT_COLUMNS:[&str;6]=["Datum","Tag","Anime","Staffel","Episode","Sprache"];
fn recent(c:&ExtensionContextV1,r:&ResponseEnvelope,d:&Document)->Result<(Vec<ProviderObservationV1>,bool,Vec<String>)>{
    heading(d,"Neue Episoden")?;
    let table=d.unique(1..d.nodes.len(),|n|n.tag=="table"&&n.class("new-episodes-table"))?;
    let head=d.unique(d.descendants(table),|n|n.tag=="thead")?;
    let columns:Vec<usize>=d.descendants(head).filter(|i|d.nodes[*i].tag=="th").collect();
    if columns.len()!=RECENT_COLUMNS.len(){return Err(());}
    for(n,want)in columns.iter().zip(RECENT_COLUMNS){if d.text(*n,64)?!=want{return Err(());}}
    let body=d.unique(d.descendants(table),|n|n.tag=="tbody")?;
    let mut out=vec![];let mut hashes=vec![];let mut rows=0;let mut partial=false;let mut skipped:Vec<String>=vec![];
    for tr in d.descendants(body){
        if d.nodes[tr].tag!="tr"{continue;}
        rows+=1;if rows>512{return Err(());}
        let links:Vec<usize>=d.descendants(tr).filter(|i|d.nodes[*i].tag=="a").collect();
        // The page always ships one hidden, link-free placeholder row for its client-side
        // language filter. Only that exact shape is skipped; a visible one is a bad row.
        if d.nodes[tr].class("new-episodes-empty")&&d.nodes[tr].attr("hidden").is_some()&&links.is_empty(){continue;}
        let parsed=(||->Result<Vec<ProviderObservationV1>>{
            let cells:Vec<usize>=d.descendants(tr).filter(|i|d.nodes[*i].tag=="td"&&d.nodes[*i].parent==tr).collect();
            if cells.len()!=RECENT_COLUMNS.len()||links.len()!=1||d.nodes[links[0]].parent!=cells[2]{return Err(());}
            let href=d.nodes[links[0]].attr("href").ok_or(())?;
            // Films are listed as season 0 (or /filme/film-N). A film has no source season and no
            // navigation season, like the films of the calendar; its S00/E badges must name the same number.
            let film=route::film(href);
            let route=if let Some((key,number))=&film{route::Route{key:key.clone(),season:None,episode:Some(number.clone())}}
                else{route::parse(href).ok_or(())?};
            if film.is_none()&&(route.season.is_none()||route.episode.is_none()){return Err(());}
            let title=d.text(links[0],1024)?;
            let date=route::date(&d.text(cells[0],128)?).ok_or(())?;
            let badges=route::join(&[&d.text(cells[3],16)?,&d.text(cells[4],16)?]);
            let(source_season,number)=if film.is_some(){(0,route::zero_label(&badges).or_else(||route::film_label(&badges)).ok_or(())?)}
                else{route::label(&badges).ok_or(())?};
            if route.episode.as_ref()!=Some(&number){return Err(());}
            let language=d.unique(d.descendants(cells[5]),|n|n.class("track-lang-compact"))?;
            let track=page::row_track(d.nodes[language].attr("aria-label").ok_or(())?,d.nodes[tr].attr("data-kind").ok_or(())?)?;
            Ok(track.into_iter().map(|track|{
                let mut o=observation(c,r,Some(route.key.clone()),title.clone(),if film.is_some(){None}else{Some(source_season)},route.season,Some(number.clone()),track);
                if film.is_some(){o.installment.kind=ObservationInstallmentKind::FILM;}
                o.source_date_text=Some(date.clone());o
            }).collect())
        })();
        match parsed{Ok(facts)=>for o in facts{push_unique(&mut out,&mut hashes,o)?;},Err(())=>{
            partial=true;let href=links.first().and_then(|a|d.nodes[*a].attr("href")).unwrap_or("<row>");
            if skipped.len()<8&&!skipped.iter().any(|v|v==href){skipped.push(href.to_string());}
        }}
    }
    Ok((out,partial,skipped))
}
fn direct(c:&ExtensionContextV1,r:&ResponseEnvelope,d:&Document,p:&RequestSpec)->Result<Vec<ProviderObservationV1>>{
    let t=c.targets.iter().find(|t|p.target_token.as_ref()==Some(&t.target_token)).ok_or(())?;
    let source_season=t.source_season.ok_or(())?;let navigation_season=t.navigation_season.ok_or(())?;let number=t.installment.number.as_deref().ok_or(())?;
    let(title,available)=page::episode(d,&p.url,navigation_season,number)?;if !available.contains(&t.track){return Ok(vec![]);}
    Ok(vec![observation(c,r,Some(t.provider_series_key.clone()),title,Some(source_season),Some(navigation_season),Some(number.into()),t.track.clone())])
}
/// A notice's coordinate line: `• S01 E07` before December 2026, now `S01 E07` without the bullet. A bulleted line is
/// always one (and fails the row when it cannot be read); a bare line only when it starts like `S01` followed by `E07`,
/// a track note or nothing, so a title such as "SPY×FAMILY" or "S.A.O." is never taken for one.
fn coordinate_line(line:&str)->bool{
    if line.starts_with('•'){return true;}
    let mut words=line.split_whitespace();
    let Some(s)=words.next()else{return false;};
    if s.strip_prefix('S').and_then(|n|route::integer(n,9999)).is_none(){return false;}
    match words.next(){None=>true,Some(e)=>e.strip_prefix('E').and_then(|n|route::integer(n,9999)).is_some()||e.starts_with('(')||e.starts_with('[')}
}
/// The schedule of `/api/calendar`: an object of `YYYY-MM-DD` days, each an array of rows naming title, time, season,
/// episode, link and language track. Every German row (`ja+de` sub, `de` dub) is a forecast for its date and time; the
/// row's `released` flag is the provider's own and stays out of the forecast (Recent and the episode page confirm).
fn calendar_api(c:&ExtensionContextV1,r:&ResponseEnvelope,body:&str)->Result<(Vec<ProviderObservationV1>,bool,Vec<String>)>{
    let wire::Value::Object(days)=wire::parse(body.as_bytes()).map_err(|_|())? else{return Err(());};
    if days.is_empty(){return Err(());}
    let mut out=vec![];let mut hashes=vec![];let mut partial=false;let mut skipped:Vec<String>=vec![];let mut rows=0usize;
    for(day,entries)in days{
        let wire::Value::Array(entries)=entries else{return Err(());};
        let Some(date)=api_date(&day)else{return Err(());};
        for entry in entries{
            rows+=1;if rows>2048{return Err(());}
            let url=field_text(&entry,"url");
            let parsed=(||->Result<Option<Vec<ProviderObservationV1>>>{
                let track_key=entry_track(&entry).ok_or(())?;
                let track=match track_key.as_str(){"de"=>ObservationTrack::DE_DUB,k if k.ends_with("+de")=>ObservationTrack::DE_SUB,_=>return Ok(None)};
                if field_text(&entry,"date").as_deref()!=Some(day.as_ref()){return Err(());}
                let time=route::time(&field_text(&entry,"time").ok_or(())?).ok_or(())?;
                let title=field_text(&entry,"title").ok_or(())?;if title.is_empty()||title.len()>1024{return Err(());}
                let season=field_int(&entry,"season").ok_or(())?;let number=field_int(&entry,"episode").ok_or(())?;
                if !(0..=9999).contains(&season)||!(1..=9999).contains(&number){return Err(());}
                let number=number.to_string();
                let url=url.clone().ok_or(())?;let film=season==0;
                // A film before its release links its series (`/anime/{key}` or `/anime/{key}/staffel-0`), after it the film itself.
                let route=if film{route::film(&url).map(|(key,n)|route::Route{key,season:None,episode:Some(n)})
                    .or_else(||route::season_zero(&url).map(|key|route::Route{key,season:None,episode:None}))
                    .or_else(||route::parse(&url).filter(|r|r.season.is_none()&&r.episode.is_none()))}
                    else{route::parse(&url)}.ok_or(())?;
                // A link names the series, its season page before release and the episode page after: each part it names must agree.
                if !film&&route.season.is_some_and(|s|s!=season){return Err(());}
                if route.episode.as_ref().is_some_and(|e|*e!=number){return Err(());}
                let mut o=observation(c,r,Some(route.key.clone()),title,if film{None}else{Some(season)},if film{None}else{route.season},Some(number),track);
                if film{o.installment.kind=ObservationInstallmentKind::FILM;}
                o.source_date_text=Some(date.clone());o.source_time_text=Some(time);o.approximate=false;
                Ok(Some(vec![o]))
            })();
            match parsed{
                Ok(Some(facts))=>for o in facts{push_unique(&mut out,&mut hashes,o)?;},
                Ok(None)=>{},
                Err(())=>{partial=true;let shown=url.unwrap_or_else(||day.to_string());if skipped.len()<8&&!skipped.iter().any(|v|*v==shown){skipped.push(shown);}}
            }
        }
    }
    Ok((out,partial,skipped))
}
fn field<'a>(v:&'a wire::Value,name:&str)->Option<&'a wire::Value>{
    let wire::Value::Object(fields)=v else{return None;};fields.iter().find(|(n,_)|n.as_ref()==name).map(|(_,v)|v)
}
fn field_text(v:&wire::Value,name:&str)->Option<String>{if let Some(wire::Value::Text(s))=field(v,name){Some(s.clone())}else{None}}
fn field_int(v:&wire::Value,name:&str)->Option<i32>{if let Some(wire::Value::Int(n))=field(v,name){Some(*n)}else{None}}
/// The row's track key, which must agree with its audio and subtitle languages: `de` is German audio, `xx+de` German subtitles.
fn entry_track(v:&wire::Value)->Option<String>{
    let key=field(v,"track").and_then(|t|field_text(t,"key"))?;
    let audio=field_text(v,"audio_lang");let subtitle=field_text(v,"subtitle_lang");
    if key=="de"&&audio.as_deref()!=Some("de"){return None;}
    if key.ends_with("+de")&&subtitle.as_deref()!=Some("de"){return None;}
    Some(key)
}
/// `2026-12-06` to the `06.12.2026` the host reads, validated as a real calendar date.
fn api_date(day:&str)->Option<String>{
    let b=day.as_bytes();if b.len()!=10||b[4]!=b'-'||b[7]!=b'-'{return None;}
    route::date(&route::join(&[&day[8..10],".",&day[5..7],".",&day[0..4]]))
}
fn postponed(c:&ExtensionContextV1,r:&ResponseEnvelope,d:&Document)->Result<(Vec<ProviderObservationV1>,bool,Vec<String>)>{
    // Two shapes: the support article of before, and since December 2026 a pinned FAQ thread whose first post is
    // `article.faq-question.faq-highlighted > div.small`, with its title in the page's only h1.
    let text=if let Ok(article)=d.unique(1..d.nodes.len(),|n|n.class("supportFAQArticle")&&n.class("supportFAQHighlight")){
        let h=d.unique(d.descendants(article),|n|n.tag=="h1")?;if !d.text(h,256)?.starts_with("Animeverschiebungen"){return Err(());}
        let p=d.unique(d.descendants(article),|n|n.tag=="p")?;d.raw_text(p,32768)?
    }else{
        let h=d.unique(1..d.nodes.len(),|n|n.tag=="h1")?;if !d.text(h,256)?.starts_with("Animeverschiebungen"){return Err(());}
        let article=d.unique(1..d.nodes.len(),|n|n.tag=="article"&&n.class("faq-question")&&n.class("faq-highlighted"))?;
        let body=d.unique(d.descendants(article),|n|n.tag=="div"&&n.class("small"))?;d.raw_text(body,32768)?
    };let mut out=vec![];let mut hashes=vec![];let mut partial=false;
    for block in text.split("----------------------------------------------------------------------"){
        let lines:Vec<_>=block.lines().map(str::trim).filter(|s|!s.is_empty()).collect();if lines.is_empty(){continue;}
        let raw_title=lines[0].trim_start_matches(['⚠','\u{fe0f}','🚨','ℹ',' ']).trim();
        let Ok(title_tracks)=notice_tracks(raw_title)else{partial=true;continue;};
        let title=notice_title(raw_title);if title.is_empty()||title.len()>1024{continue;}
        for(i,line)in lines.iter().enumerate(){
            if !coordinate_line(line){continue;}let coordinate=line.trim_start_matches('•').trim();let mut words=coordinate.split_whitespace();
            // The explanatory example is not a rejected source fact or a missing release.
            if coordinate=="Staffel Folge"{continue;}
            let s=words.next().unwrap_or("");let e=words.next().unwrap_or("");
            let season_only=e.is_empty()||(words.clone().next().is_none()&&(e.starts_with('(')||e.starts_with('['))&&notice_tracks(line).is_ok_and(|t|!t.is_empty()));
            let coordinates=if season_only{s.strip_prefix('S').and_then(|s|route::integer(s,9999)).map(|s|(s,None))}
                else{route::label(&route::join(&[s,e])).map(|(s,n)|(s,Some(n)))};
            let Some((season,number))=coordinates else{partial=true;continue;};
            let Ok(line_tracks)=notice_tracks(line)else{partial=true;continue;};
            let line_tracks=if line_tracks.is_empty(){title_tracks.clone()}else{
                if !title_tracks.is_empty()&&line_tracks.iter().any(|t|!title_tracks.contains(t)){partial=true;continue;}line_tracks};
            let mut seen=false;
            for date_line in lines.iter().skip(i+1).take_while(|s|!coordinate_line(s)){
                let down=date_line.contains('▼');let up=date_line.contains('▲');
                if down&&up{partial=true;continue;}
                let marker=if down{ObservationScheduleMarker::POSTPONED}else if up{ObservationScheduleMarker::RESCHEDULED}else{continue;};seen=true;
                let Ok(date_tracks)=notice_tracks(date_line)else{partial=true;continue;};
                let tracks=if !line_tracks.is_empty()&&!date_tracks.is_empty(){
                    if date_tracks.iter().any(|t|!line_tracks.contains(t)){partial=true;continue;}date_tracks.clone()
                }else if !date_tracks.is_empty(){date_tracks.clone()}else if !line_tracks.is_empty(){line_tracks.clone()}else{vec![ObservationTrack::UNKNOWN]};
                for track in tracks{
                    let mut o=observation(c,r,None,title.into(),Some(season),None,number.clone(),track);o.source_raw_text=Some(route::join(&[coordinate," ",date_line]));
                    if number.is_none(){
                        o.diagnostics.push(diagnostic("SEASON_WIDE_NOTICE_NO_EPISODE"));
                        let raw=o.source_raw_text.as_mut().ok_or(())?;
                        for explanation in lines.iter().skip(i+1).take_while(|s|!coordinate_line(s)){
                            if !explanation.contains('▼')&&!explanation.contains('▲'){raw.push(' ');raw.push_str(explanation);}
                        }
                    }
                    if o.source_raw_text.as_ref().is_some_and(|s|s.len()>2048){partial=true;continue;}
                    o.schedule_marker=marker.clone();o.correction_marker=Some("POSTPONEMENT_NOTICE_UNBOUND".into());o.diagnostics.push(diagnostic("UNBOUND_PROVIDER_IDENTITY"));push_unique(&mut out,&mut hashes,o)?;
                }
            }if !seen{partial=true;}
        }
    }Ok((out,partial,vec![]))
}
pub fn parse(bytes:&[u8])->Vec<u8>{
    let Ok(input)=decode::<ParseInputV1>(bytes,4*1024*1024)else{return error();};let Ok(plan)=release_plan(&input.context)else{return error();};
    let _=abi::diagnostic_text("de.aniworld wire decoded");
    if input.responses.iter().enumerate().any(|(i,r)|input.responses.iter().take(i).any(|v|v.request_id==r.request_id)){return error();}
    let mut observations=vec![];let mut reports=vec![];
    for r in &input.responses{
        let result=(||->Result<(Vec<ProviderObservationV1>,bool,Vec<String>)>{
            let p=plan.iter().find(|p|p.request_id==r.request_id&&p.source_role==r.source_role).ok_or(())?;
            // The calendar answers JSON from its API since the December 2026 redesign; the HTML grammar stays for old captures.
            if r.source_role==SourceRole::CALENDAR&&r.body_utf8.as_deref().is_some_and(|b|b.trim_start().starts_with('{')){
                let body=page::json_body(&r.status,r.http_status,r.final_url.as_deref(),r.body_utf8.as_deref(),r.source_hash.as_deref(),&p.url)?;
                let _=abi::diagnostic_text("de.aniworld JSON parsed");
                let facts=calendar_api(&input.context,r,body);let _=abi::diagnostic_text("de.aniworld facts parsed");return facts;
            }
            // The postponement thread is asked for by its id and redirects to a slug that names its last update.
            let expected=if r.source_role==SourceRole::POSTPONEMENT{route::postponement_final(r.final_url.as_deref()).ok_or(())?}else{p.url.clone()};
            let d=page::page(&r.status,r.http_status,r.final_url.as_deref(),r.body_utf8.as_deref(),r.source_hash.as_deref(),&expected)?;
            let _=abi::diagnostic_text("de.aniworld HTML parsed");
            let facts=match r.source_role{SourceRole::CALENDAR=>calendar(&input.context,r,&d),SourceRole::RECENT=>recent(&input.context,r,&d),SourceRole::POSTPONEMENT=>postponed(&input.context,r,&d),SourceRole::DIRECT=>Ok((direct(&input.context,r,&d,p)?,false,vec![]))};
            let _=abi::diagnostic_text("de.aniworld facts parsed");facts
        })();
        let(outcome,diagnostics)=match result{
            Ok((facts,partial,skipped))=>{if observations.len()+facts.len()>512{return error();}observations.extend(facts);(if partial{ExtensionReportOutcome::PARTIAL}else{ExtensionReportOutcome::SUCCESS},if partial{vec![skipped_rows("AMBIGUOUS_OR_INVALID_ROW",&skipped)]}else{vec![]})},
            Err(())=>(ExtensionReportOutcome::FAILURE,vec![diagnostic("INVALID_PAGE_OR_PROVENANCE")]),
        };reports.push(ResponseReportV1{request_id:r.request_id.clone(),outcome,diagnostics});
    }
    let _=abi::diagnostic_text("de.aniworld release parse");let output=bounded::encode_parse_output(&ParseOutputV1{schema_version:1,observations,response_reports:reports},1024*1024).unwrap_or_else(|_|error());
    let _=abi::diagnostic_text("de.aniworld wire encoded");output
}
