use super::*;
use alloc::{string::ToString,vec};
use arex_sdk::*;
use bounded::{decode,encode};
const RECENT:&str=include_str!("../fixtures/recent.html");
const CALENDAR:&str=include_str!("../fixtures/calendar.html");
const EPISODE:&str=include_str!("../fixtures/episode.html");
const SERIES:&str=include_str!("../fixtures/series.html");
const POSTPONEMENT:&str=include_str!("../fixtures/postponement.html");
const CALENDAR_API:&str=include_str!("../fixtures/calendar-api.json");
const POSTPONEMENT_FAQ:&str=include_str!("../fixtures/postponement-faq.html");
fn context(roles:Vec<SourceRole>)->ExtensionContextV1{ExtensionContextV1{extension_id:"de.aniworld".into(),provider_id:"aniworld".into(),source_roles:roles,observed_at:"2026-09-30T12:00:00Z".into(),targets:vec![]}}
fn response(role:SourceRole,body:&str)->ResponseEnvelope{
    let(id,url)=match role{SourceRole::RECENT=>("recent",route::RECENT),SourceRole::CALENDAR=>("calendar",route::CALENDAR),SourceRole::POSTPONEMENT=>("postponement",route::POSTPONEMENT),SourceRole::DIRECT=>("direct-0","https://aniworld.to/anime/fixture-series/staffel-1/episode-1")};
    ResponseEnvelope{request_id:id.into(),source_role:role,status:ExtensionResponseStatus::OK,http_status:Some(200),final_url:Some(url.into()),body_utf8:Some(body.into()),source_hash:Some("a".repeat(64))}
}
fn parse_input(c:ExtensionContextV1,responses:Vec<ResponseEnvelope>)->Vec<u8>{encode(&ParseInputV1{schema_version:1,context:c,responses},4*1024*1024).unwrap()}
fn listing(role:SourceRole,body:&str)->ParseOutputV1{decode(&parse(&parse_input(context(vec![role.clone()]),vec![response(role,body)])),1024*1024).unwrap()}
fn direct_result(body:&str)->ParseOutputV1{let mut c=context(vec![SourceRole::DIRECT]);c.targets.push(target());decode(&parse(&parse_input(c,vec![response(SourceRole::DIRECT,body)])),1024*1024).unwrap()}
fn nav(kind:NavigationTargetKind)->NavigationContextV1{let ep=kind==NavigationTargetKind::EPISODE;NavigationContextV1{schema_version:1,extension_id:"de.aniworld".into(),provider_id:"aniworld".into(),observed_at:"2026-09-30T12:00:00Z".into(),target_kind:kind,target_token:"n1".into(),provider_series_key:"fixture-series".into(),provider_route_hint:None,source_season:if ep{Some(1)}else{None},provider_episode:if ep{Some("1".into())}else{None},track:if ep{Some(ObservationTrack::DE_SUB)}else{None}}}
fn navigate(c:NavigationContextV1,body:&str)->NavigationParseOutputV1{
    let expected=navigation::navigation_url(&c).unwrap_or_else(||"https://aniworld.to/invalid".into());
    let i=NavigationParseInputV1{schema_version:1,context:c,responses:vec![NavigationResponseEnvelopeV1{request_id:"navigation".into(),status:ExtensionResponseStatus::OK,http_status:Some(200),final_url:Some(expected),body_utf8:Some(body.into()),source_hash:Some("a".repeat(64))}]};
    decode(&nav_parse(&encode(&i,4*1024*1024).unwrap()),65536).unwrap()
}
#[test]fn release_plan_all_roles_and_direct(){let mut c=context(vec![SourceRole::CALENDAR,SourceRole::RECENT,SourceRole::POSTPONEMENT,SourceRole::DIRECT]);c.targets.push(target());let out:PlanOutputV1=decode(&plan(&encode(&PlanInputV1{schema_version:1,context:c},262144).unwrap()),65536).unwrap();assert_eq!(out.requests.len(),4);assert_eq!(out.requests[3].target_token.as_deref(),Some("t1"));}
fn target()->ExtensionTargetV1{ExtensionTargetV1{target_token:"t1".into(),provider_series_key:"fixture-series".into(),provider_url:None,source_season:Some(1),navigation_season:Some(1),installment:InstallmentV1{kind:ObservationInstallmentKind::EPISODE,number:Some("1".into())},track:ObservationTrack::DE_SUB}}
#[test]fn plan_never_guesses_direct(){let mut c=context(vec![SourceRole::DIRECT]);let mut t=target();t.source_season=None;c.targets.push(t);assert!(release::release_plan(&c).unwrap().is_empty());c.targets[0]=target();c.targets[0].provider_url=Some("https://evil.test/1".into());assert!(release::release_plan(&c).unwrap().is_empty());}
#[test]fn direct_cap_and_track_dedup(){let mut c=context(vec![SourceRole::DIRECT]);for i in 1..=8{let mut t=target();t.target_token=format!("t{i}");t.installment.number=Some(i.to_string());c.targets.push(t);}assert_eq!(release::release_plan(&c).unwrap().len(),4);}
#[test]fn recent_sub_and_dub_separate(){let o=listing(SourceRole::RECENT,RECENT);assert_eq!(o.observations.len(),2);assert_eq!(o.observations[0].track,ObservationTrack::DE_SUB);assert_eq!(o.observations[1].track,ObservationTrack::DE_DUB);assert!(o.observations.iter().all(|o|o.claim_kind==ObservationClaimKind::RELEASE_LISTING&&o.provider_series_key.as_deref()==Some("fixture-series")));}
/// A recent-table film row: the live site lists films as season 0, `S00` and `E01` badges.
fn film_rows(route:&str,season_badge:&str,episode_badge:&str)->String{
    RECENT.replace("/anime/fixture-series/staffel-1/episode-1",route).replace(">S01<",&format!(">{season_badge}<")).replace(">E01<",&format!(">{episode_badge}<"))
}
#[test]fn recent_films_keep_film_identity_without_a_season_or_episode_guess(){
    for route in ["/anime/fixture-series/staffel-0/episode-1","/anime/fixture-series/filme/film-1"]{
        let out=listing(SourceRole::RECENT,&film_rows(route,"S00","E01"));
        assert_eq!(out.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS,"{route}");
        assert_eq!(out.observations.len(),2,"{route}");
        assert!(out.observations.iter().all(|o|o.installment.kind==ObservationInstallmentKind::FILM&&o.installment.number.as_deref()==Some("1")&&o.source_season.is_none()&&o.navigation_season.is_none()),"{route}");
        assert!(out.observations.iter().all(|o|o.source_date_text.as_deref()==Some("30.09.2026")),"{route}");
    }
    // The film URL is deliberately excluded from episode navigation plans.
    let mut c=nav(NavigationTargetKind::EPISODE);c.provider_route_hint=Some("/anime/fixture-series/staffel-0/episode-1".into());
    assert!(navigation::navigation_url(&c).is_none());
    c.provider_route_hint=Some("/anime/fixture-series/filme/film-1".into());
    assert!(navigation::navigation_url(&c).is_none());
}
#[test]fn film_route_label_mismatch_and_hostile_routes_fail_closed(){
    for route in ["/anime/fixture-series/staffel-0/episode-2","/anime/fixture-series/staffel-0/episode-01","/anime/fixture-series/staffel-0/episode-1/extra","/anime/fixture-series/staffel-0/episode-1?x=1","/anime/fixture-series/filme/film-2","/anime/fixture-series/filme/film-01","/anime/fixture-series/filme/film-1/extra","/anime/fixture-series/filme/film-1?x=1","/anime/fixture-series/staffel-00/episode-1"]{
        let out=listing(SourceRole::RECENT,&film_rows(route,"S00","E01"));assert!(out.observations.is_empty(),"{route}");
        assert_eq!(out.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL,"{route}");
    }
    // A season-0 link whose badges claim a regular season or a different number is not a film.
    for (season,episode) in [("S01","E01"),("S00","E02"),("S0","E01"),("S000","E01"),("Film","02")]{
        let out=listing(SourceRole::RECENT,&film_rows("/anime/fixture-series/staffel-0/episode-1",season,episode));
        assert!(out.observations.is_empty(),"{season} {episode}");assert_eq!(out.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL,"{season} {episode}");
    }
    // The old "Film 01" badge spelling still names the same film.
    assert_eq!(listing(SourceRole::RECENT,&film_rows("/anime/fixture-series/filme/film-1","Film","01")).observations.len(),2);
    // A regular link with season-0 badges contradicts itself too.
    let body=RECENT.replace(">S01<",">S00<");
    assert!(listing(SourceRole::RECENT,&body).observations.is_empty());
}
#[test]fn season_wide_postponement_retains_unknown_episode_and_raw_reason(){
    let body=POSTPONEMENT.replace("Fixture Series","Fixture Series [Dub]").replace("• S01 E12","• S01")
        .replace("📅 23.09. ▼ 30.09. (Sub)<br>","").replace("📅 14.10. ▼ 21.10. (Dub)","📅 24.04. ▼ ?<br>Publisher removed the dub for quality reasons");
    let out=listing(SourceRole::POSTPONEMENT,&body);
    assert_eq!(out.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS);
    let notice=&out.observations[0];assert_eq!(out.observations.len(),1);
    assert_eq!(notice.raw_title,"Fixture Series");assert_eq!(notice.track,ObservationTrack::DE_DUB);
    assert_eq!(notice.source_season,Some(1));assert_eq!(notice.installment.kind,ObservationInstallmentKind::UNKNOWN);
    assert!(notice.installment.number.is_none()&&notice.parsed_timestamp.is_none()&&notice.provider_series_key.is_none());
    assert!(notice.source_raw_text.as_ref().unwrap().contains("quality reasons"));
}
#[test]fn explanatory_notice_template_is_not_a_missing_fact(){
    let body=POSTPONEMENT.replace("<p>","<p>Bsp:<br>⚠️ Anime<br>• Staffel Folge<br>Alter Termin ► Neuer Termin<br>( ► anderweitiger Grund | ▼ nach hinten verschoben | ▲ vorgezogen )<br>");
    let out=listing(SourceRole::POSTPONEMENT,&body);
    assert_eq!(out.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS);
    assert_eq!(out.observations,listing(SourceRole::POSTPONEMENT,POSTPONEMENT).observations);
}
#[test]fn conflicting_header_and_notice_tracks_do_not_invent_a_track(){
    let out=listing(SourceRole::POSTPONEMENT,&POSTPONEMENT.replace("Fixture Series","Fixture Series [Dub]"));
    assert_eq!(out.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);
    assert_eq!(out.observations.len(),1);assert_eq!(out.observations[0].track,ObservationTrack::DE_DUB);
}
#[test]fn forecast_never_confirms_even_online(){let body=CALENDAR.replace("~ 12:00 Uhr","~ 12:00 Uhr <span title='Stream online!'>online</span>");let o=listing(SourceRole::CALENDAR,&body);assert_eq!(o.observations.len(),2);assert!(o.observations.iter().all(|o|o.claim_kind==ObservationClaimKind::FORECAST&&o.approximate&&o.parsed_timestamp.is_none()));}
#[test]fn malformed_calendar_facts_are_partial_and_row_local(){
    let bad_day=listing(SourceRole::CALENDAR,&CALENDAR.replace("30.09.2026","31.02.2026"));
    assert!(bad_day.observations.is_empty());assert_eq!(bad_day.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);
    let bad_time=listing(SourceRole::CALENDAR,&CALENDAR.replace("~ 12:00 Uhr","~ 25:99 Uhr"));
    assert_eq!(bad_time.observations.len(),1);assert_eq!(bad_time.observations[0].track,ObservationTrack::DE_DUB);
    assert_eq!(bad_time.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);
}
#[test]fn a_calendar_film_row_is_read_as_a_film_in_both_spellings(){
    for label in ["S00E02","Film 2","Film2"]{
        let body=CALENDAR.replace("S01E01<img class=\"flag\" title=\"Episode 1 mit deutschem Untertitel\"",&alloc::format!("{}<img class=\"flag\" title=\"Episode 1 mit deutschem Untertitel\"",label));
        let o=listing(SourceRole::CALENDAR,&body);
        assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS,"{}",label);
        let film=o.observations.iter().find(|o|o.installment.kind==ObservationInstallmentKind::FILM).expect("a film observation");
        assert_eq!(film.installment.number.as_deref(),Some("2"),"{}",label);
        assert!(film.source_season.is_none(),"{}",label);
    }
}
#[test]fn an_unreadable_calendar_label_is_named_next_to_its_link(){
    let body=CALENDAR.replace("S01E01<img class=\"flag\" title=\"Episode 1 mit deutschem Untertitel\"","OVA<img class=\"flag\" title=\"Episode 1 mit deutschem Untertitel\"");
    let o=listing(SourceRole::CALENDAR,&body);
    assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);
    assert!(o.response_reports[0].diagnostics[0].message.contains("fixture-series(OVA)"),"{}",o.response_reports[0].diagnostics[0].message);
}
#[test]fn a_partial_report_names_the_rows_it_skipped(){
    let bad_time=listing(SourceRole::CALENDAR,&CALENDAR.replace("~ 12:00 Uhr","~ 25:99 Uhr"));
    let d=&bad_time.response_reports[0].diagnostics[0];
    assert_eq!(d.code,"AMBIGUOUS_OR_INVALID_ROW");
    assert!(d.message.starts_with("AMBIGUOUS_OR_INVALID_ROW: "),"{}",d.message);
    assert!(d.message.len()<=256&&!d.message.contains("/anime/"),"{}",d.message);
    let clean=listing(SourceRole::CALENDAR,CALENDAR);assert!(clean.response_reports[0].diagnostics.is_empty());
}
#[test]fn postponements_are_unbound_facts(){let o=listing(SourceRole::POSTPONEMENT,POSTPONEMENT);assert_eq!(o.observations.len(),2);assert!(o.observations.iter().all(|o|o.provider_series_key.is_none()&&o.claim_kind==ObservationClaimKind::CORRECTION&&o.parsed_timestamp.is_none()&&o.schedule_marker==ObservationScheduleMarker::POSTPONED));assert_ne!(o.observations[0].track,o.observations[1].track);}
#[test]fn combined_postponement_track_expands_to_sub_and_dub(){let body=POSTPONEMENT.replace("(Sub)","(Sub+Dub)");let o=listing(SourceRole::POSTPONEMENT,&body);assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS);assert_eq!(o.observations.len(),3);assert!(o.observations.iter().any(|o|o.track==ObservationTrack::DE_SUB));assert!(o.observations.iter().filter(|o|o.track==ObservationTrack::DE_DUB).count()>=2);}
#[test]fn conflicting_notice_markers_do_not_choose_a_track_or_direction(){
    for body in [POSTPONEMENT.replace("(Sub)","(Sub) (Dub)").replace("(Dub)","(Sub) (Dub)"),POSTPONEMENT.replace("▼","▼ ▲")]{
        let o=listing(SourceRole::POSTPONEMENT,&body);assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);
    }
}
#[test]fn multiple_wall_dates_or_times_are_ambiguous(){
    let recent=listing(SourceRole::RECENT,&RECENT.replace("30.09.2026","30.09.2026 01.10.2026"));assert!(recent.observations.is_empty());
    let calendar=listing(SourceRole::CALENDAR,&CALENDAR.replace(" Uhr"," 13:00 Uhr"));assert!(calendar.observations.is_empty());
}
#[test]fn missing_episode_metadata_is_failure_not_absence(){
    let mut c=context(vec![SourceRole::DIRECT]);c.targets.push(target());let o:ParseOutputV1=decode(&parse(&parse_input(c,vec![response(SourceRole::DIRECT,include_str!("../fixtures/missing-episode.html"))])),1048576).unwrap();
    assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);
}
#[test]fn direct_requires_actual_track_and_hoster(){let mut c=context(vec![SourceRole::DIRECT]);c.targets.push(target());let o:ParseOutputV1=decode(&parse(&parse_input(c.clone(),vec![response(SourceRole::DIRECT,EPISODE)])),1048576).unwrap();assert_eq!(o.observations.len(),1);assert_eq!(o.observations[0].claim_kind,ObservationClaimKind::DIRECT_AVAILABILITY);c.targets[0].track=ObservationTrack::DE_DUB;let o:ParseOutputV1=decode(&parse(&parse_input(c,vec![response(SourceRole::DIRECT,EPISODE)])),1048576).unwrap();assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS);}
#[test]fn direct_coordinate_mismatch_fails_closed(){
    let body=EPISODE.replace("· Episode 1","· Episode 2");
    let o=direct_result(&body);assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);
}
#[test]fn contradictory_language_markers_fail_closed_without_poisoning_other_recent_rows(){
    let body=RECENT.replacen("<tr data-kind=\"sub\">","<tr data-kind=\"dub\">",1);
    let o=listing(SourceRole::RECENT,&body);assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);assert_eq!(o.observations.len(),1);assert_eq!(o.observations[0].track,ObservationTrack::DE_DUB);
    let body=EPISODE.replace("data-language-label=\"Deutsch · Untertitel\"","data-language-label=\"Englisch · Untertitel\"");
    let o=direct_result(&body);assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);
}
const EN_LANGUAGE:&str="title=\"Audio Japanisch · Untertitel Englisch\">";
const EN_HOST:&str="data-language-id=\"2\">Fixture Host</button>\n          </li>\n";
#[test]fn repeated_language_track_key_fails_closed(){
    let body=EPISODE.replace("data-track-key=\"ja+en\" aria-pressed","data-track-key=\"ja+de\" aria-pressed");
    let o=direct_result(&body);assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);
}
#[test]fn distinct_foreign_track_keys_do_not_poison_german_direct_track(){
    let body=EPISODE.replacen(EN_LANGUAGE,"title=\"Audio Japanisch · Untertitel Englisch\"></button><button type=\"button\" class=\"hb-lang hb-lang-item\" data-track-key=\"ja+fr\" title=\"Audio Japanisch · Untertitel Französisch\">",1)
        .replacen(EN_HOST,"data-language-id=\"2\">Fixture Host</button>\n          </li>\n<li class=\"hb-host-li\" data-track-key=\"ja+fr\" data-hb-link-id=\"990003\"><button class=\"hb-host-item\" data-link-id=\"990003\" data-play-url=\"/r?t=fixture-token-990003\" data-language-label=\"Französisch · Untertitel\" data-track-key=\"ja+fr\">Fixture Host</button></li>\n",1);
    let o=direct_result(&body);assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS);assert_eq!(o.observations.len(),1);assert_eq!(o.observations[0].track,ObservationTrack::DE_SUB);
}
fn with_german_dub(body:&str)->String{
    body.replacen(EN_LANGUAGE,"title=\"Audio Japanisch · Untertitel Englisch\"></button><button type=\"button\" class=\"hb-lang hb-lang-item\" data-track-key=\"de\" title=\"Synchronisation Deutsch\">",1)
        .replacen(EN_HOST,"data-language-id=\"2\">Fixture Host</button>\n          </li>\n<li class=\"hb-host-li\" data-track-key=\"de\" data-hb-link-id=\"990004\"><button class=\"hb-host-item\" data-link-id=\"990004\" data-play-url=\"/r?t=fixture-token-990004\" data-language-label=\"Deutsch · Synchron\" data-track-key=\"de\" data-language-id=\"1\">Fixture Host</button></li>\n",1)
}
#[test]fn german_dub_track_key_is_direct_de_dub(){
    let mut c=context(vec![SourceRole::DIRECT]);let mut t=target();t.track=ObservationTrack::DE_DUB;c.targets.push(t);
    let o:ParseOutputV1=decode(&parse(&parse_input(c,vec![response(SourceRole::DIRECT,&with_german_dub(EPISODE))])),1048576).unwrap();
    assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS);assert_eq!(o.observations.len(),1);assert_eq!(o.observations[0].track,ObservationTrack::DE_DUB);
    let mut c=nav(NavigationTargetKind::EPISODE);c.track=Some(ObservationTrack::DE_DUB);assert_eq!(navigate(c,&with_german_dub(EPISODE)).targets.len(),1);
}
#[test]fn host_rows_that_contradict_their_track_fail_closed(){
    for body in [
        // The key promises German audio, the label German subtitles.
        with_german_dub(EPISODE).replace("data-language-label=\"Deutsch · Synchron\"","data-language-label=\"Deutsch · Untertitel\""),
        // Row and button name different tracks or links.
        EPISODE.replacen("data-hb-link-id=\"990001\"","data-hb-link-id=\"990009\"",1),
        EPISODE.replacen("<li class=\"hb-host-li\" data-track-key=\"ja+de\"","<li class=\"hb-host-li\" data-track-key=\"ja+en\"",1),
        // A host row for a track the language selector never declared.
        EPISODE.replace("data-track-key=\"ja+en\" aria-pressed=\"false\"","data-track-key=\"ko+en\" aria-pressed=\"false\""),
        // German audio with a German subtitle is not a known track shape.
        EPISODE.replace("ja+de","de+de"),
    ]{
        let o=direct_result(&body);assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);
    }
}
#[test]fn episode_title_context_is_required_and_exact(){
    for (from,to) in [("· Staffel 1","· Season 1"),("· Episode 1","· Folge 1"),("· Staffel 1","· Staffel 01"),("Fixture Series\n","")]{
        let body=EPISODE.replace(from,to);assert_ne!(body,EPISODE);
        let o=direct_result(&body);assert!(o.observations.is_empty(),"{to}");assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);
    }
    let o=direct_result(&EPISODE.replace("Fixture Series\n","Fixture · Series\n"));assert_eq!(o.observations.len(),1);assert_eq!(o.observations[0].raw_title,"Fixture · Series");
}
#[test]fn invalid_hoster_links_are_not_availability(){
    for body in [EPISODE.replace("data-play-url=\"/r?t=","data-play-url=\"/elsewhere?t="),EPISODE.replace("/r?t=fixture-token-990001","/r?t="),EPISODE.replace("990001","99x001")]{
        let o=direct_result(&body);assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS);
    }
}
#[test]fn split_cour_direct_uses_navigation_season_but_preserves_source_season(){let mut c=context(vec![SourceRole::DIRECT]);let mut t=target();t.source_season=Some(1);t.navigation_season=Some(2);t.installment.number=Some("15".into());c.targets.push(t);let plan=release::release_plan(&c).unwrap();assert_eq!(plan[0].url,"https://aniworld.to/anime/fixture-series/staffel-2/episode-15");let body=split_episode();let mut r=response(SourceRole::DIRECT,&body);r.final_url=Some(plan[0].url.clone());let o:ParseOutputV1=decode(&parse(&parse_input(c,vec![r])),1048576).unwrap();assert_eq!(o.observations.len(),1);assert_eq!(o.observations[0].source_season,Some(1));assert_eq!(o.observations[0].navigation_season,Some(2));}
#[test]fn empty_truncated_irrelevant_antibot_fail_closed(){for body in ["","<html><body><h1>Neue Episoden</h1>","<html><body><h1>Shop</h1></body></html>","<html><body><h1>Checking your browser</h1></body></html>",include_str!("../fixtures/bot.html")]{let o=listing(SourceRole::RECENT,body);assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);}}
#[test]fn malformed_dates_do_not_release(){for date in ["31.02.2026","99.09.2026","30.13.2026","30.09.XXXX"]{let o=listing(SourceRole::RECENT,&RECENT.replace("30.09.2026",date));assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);}}
#[test]fn malformed_coordinates_do_not_release(){for (from,to) in [(">E01<",">E02<"),(">E01<",">E1-3<"),(">S01<",">S?<"),(">E01<",">E01.5<"),(">S01<",">S01 E01<")]{let o=listing(SourceRole::RECENT,&RECENT.replace(from,to));assert!(o.observations.is_empty(),"{to}");assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);}}
#[test]fn unknown_tracks_fail_closed_without_release_authority(){let body=RECENT.replace("aria-label=\"Deutsch · Untertitel\"","aria-label=\"unknown\"").replace("aria-label=\"Deutsch · Synchron\"","aria-label=\"Deutsch\"");let o=listing(SourceRole::RECENT,&body);assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);}
#[test]fn known_foreign_tracks_are_ignored_without_poisoning_german_rows(){let body=RECENT.replace("aria-label=\"Deutsch · Untertitel\"","aria-label=\"Englisch · Untertitel\"");let o=listing(SourceRole::RECENT,&body);assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS);assert_eq!(o.observations.len(),1);assert_eq!(o.observations[0].track,ObservationTrack::DE_DUB);}
#[test]fn duplicate_entries_collapse(){let o=listing(SourceRole::RECENT,include_str!("../fixtures/duplicate-row.html"));assert_eq!(o.observations,listing(SourceRole::RECENT,RECENT).observations);}
#[test]fn dedup_preserves_same_coordinates_with_distinct_wall_dates(){
    let duplicate=include_str!("../fixtures/duplicate-row.html");let split=duplicate.replacen("30.09.2026","01.10.2026",1);
    let o=listing(SourceRole::RECENT,&split);assert_eq!(o.observations.len(),3);
    assert_eq!(o.observations.iter().filter(|v|v.track==ObservationTrack::DE_SUB).count(),2);
}
#[test]fn response_provenance_and_transport_fail_closed(){let c=context(vec![SourceRole::RECENT]);for variant in 0..4{let mut r=response(SourceRole::RECENT,RECENT);match variant{0=>r.final_url=Some(route::CALENDAR.into()),1=>r.source_hash=Some("X".repeat(64)),2=>r.http_status=Some(403),_=>r.status=ExtensionResponseStatus::CANCELLED};let o:ParseOutputV1=decode(&parse(&parse_input(c.clone(),vec![r])),1048576).unwrap();assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);}}
#[test]fn overview_exact_and_bound(){let o=navigate(nav(NavigationTargetKind::OVERVIEW),SERIES);assert_eq!(o.targets.len(),1);assert_eq!(o.targets[0].url,"https://aniworld.to/anime/fixture-series");assert_eq!(o.targets[0].request_id.as_deref(),Some("navigation"));}
#[test]fn episode_exact_no_overview_fallback(){let c=nav(NavigationTargetKind::EPISODE);let o=navigate(c.clone(),EPISODE);assert_eq!(o.targets.len(),1);assert_eq!(o.targets[0].provider_episode.as_deref(),Some("1"));assert!(navigate(c,SERIES).targets.is_empty());}
#[test]fn split_cour_uses_supplied_provider_coordinates(){let mut c=nav(NavigationTargetKind::EPISODE);c.source_season=Some(2);c.provider_episode=Some("15".into());let body=split_episode();let o=navigate(c,&body);assert_eq!(o.targets.len(),1);assert_eq!(o.targets[0].source_season,Some(2));assert_eq!(o.targets[0].provider_episode.as_deref(),Some("15"));}
#[test]fn missing_episode_or_dub_never_returns_target(){let mut c=nav(NavigationTargetKind::EPISODE);c.track=Some(ObservationTrack::DE_DUB);assert!(navigate(c,EPISODE).targets.is_empty());assert!(navigate(nav(NavigationTargetKind::EPISODE),include_str!("../fixtures/missing-episode.html")).targets.is_empty());let body=EPISODE.replace("hb-host-item","unavailable");assert!(navigate(nav(NavigationTargetKind::EPISODE),&body).targets.is_empty());}
#[test]fn malformed_routes_plan_nothing(){for hint in ["https://evil.test/a","/anime/other","/anime/fixture-series/staffel-2","/anime/fixture-series/staffel-1/episode-2","/anime/stream/fixture-series/staffel-1/episode-1"]{let mut c=nav(NavigationTargetKind::EPISODE);c.provider_route_hint=Some(hint.into());let o:NavigationPlanOutputV1=decode(&nav_plan(&encode(&c,65536).unwrap()),65536).unwrap();assert!(o.requests.is_empty());}}
#[test]fn canonical_or_final_redirect_mismatch_fails(){let body=EPISODE.replace("rel=\"canonical\"","rel=\"other\"");assert!(navigate(nav(NavigationTargetKind::EPISODE),&body).targets.is_empty());let body=EPISODE.replace("href=\"/anime/fixture-series/staffel-1/episode-1\"","href=\"/anime/other/staffel-1/episode-1\"");assert!(navigate(nav(NavigationTargetKind::EPISODE),&body).targets.is_empty());}
#[test]fn hostile_bytes_do_not_panic(){for body in ["<a href='unterminated>","<!-- unterminated","<main><div></main>","<img data-lang-key='3' data-lang-key='1'>","<script><h1>fake</h1>","😀<"]{let o=listing(SourceRole::RECENT,body);assert!(o.observations.is_empty());}}
#[test]fn oversized_logical_list_fails_whole_response(){let start=RECENT.find("<tr data-kind=\"sub\">").unwrap();let end=RECENT.find("<tr data-kind=\"dub\">").unwrap();let body=RECENT.replacen(&RECENT[start..end],&RECENT[start..end].repeat(513),1);let o=listing(SourceRole::RECENT,&body);assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);}
#[test]fn shuffled_row_attributes_keep_semantics(){let body=RECENT.replace("<span class=\"track-lang-compact\" role=\"group\" aria-label=\"Deutsch · Untertitel\">","<span aria-label=\"Deutsch · Untertitel\" role=\"group\" class=\"track-lang-compact extra\">").replace("class=\"text-white text-decoration-none fw-medium\"","class=\"fw-medium\" title=\"Fixture Series\"");assert_eq!(listing(SourceRole::RECENT,&body).observations,listing(SourceRole::RECENT,RECENT).observations);}
#[test]fn invalid_json_schema_identity_rejected(){for b in [b"{}".as_slice(),b"\xff",b"{\"schemaVersion\":2}",b"{\"schemaVersion\":1,\"schemaVersion\":1}"]{assert_eq!(plan(b),error());assert_eq!(parse(b),error());assert_eq!(nav_plan(b),error());assert_eq!(nav_parse(b),error());}let mut c=context(vec![SourceRole::RECENT]);c.provider_id="other".into();assert!(release::release_plan(&c).is_err());}

#[test]fn calendar_series_root_preserves_forecast_coordinates_without_navigation_guess(){
    let o=listing(SourceRole::CALENDAR,CALENDAR);
    assert_eq!(o.observations.len(),2);
    assert!(o.observations.iter().all(|v|v.claim_kind==ObservationClaimKind::FORECAST&&v.source_season==Some(1)&&v.navigation_season.is_none()&&v.installment.number.as_deref()==Some("1")));
    let explicit=CALENDAR.replace("href=\"/anime/fixture-series\"","href=\"/anime/fixture-series/staffel-2/episode-1\"");
    assert!(listing(SourceRole::CALENDAR,&explicit).observations.iter().all(|v|v.source_season==Some(1)&&v.navigation_season==Some(2)));
    let mismatch=CALENDAR.replace("href=\"/anime/fixture-series\"","href=\"/anime/fixture-series/staffel-2/episode-2\"");
    assert!(listing(SourceRole::CALENDAR,&mismatch).observations.is_empty());
}

fn split_episode()->String{EPISODE.replace("staffel-1/episode-1","staffel-2/episode-15").replace("· Staffel 1","· Staffel 2").replace("· Episode 1","· Episode 15")}
#[test]fn recent_table_header_must_match_column_contract(){
    for (from,to) in [("<th scope=\"col\" class=\"py-3\">Tag</th>",""),("Staffel</th>","Season</th>"),("Datum</th>","Datum</th><th>Extra</th>")]{
        let o=listing(SourceRole::RECENT,&RECENT.replace(from,to));assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);
    }
}
#[test]fn recent_rows_need_exactly_one_series_link_and_six_cells(){
    for body in [
        RECENT.replacen("<span class=\"text-white-50\">Mittwoch</span>","<a href=\"/anime/other/staffel-1/episode-1\">Other</a>",1),
        RECENT.replacen("<td class=\"py-1 align-middle\"><span class=\"text-white-50\">Mittwoch</span></td>","",1),
        RECENT.replacen("href=\"/anime/fixture-series/staffel-1/episode-1\"","href=\"/anime/fixture-series\"",1),
        RECENT.replacen("href=\"/anime/fixture-series/staffel-1/episode-1\"","href=\"/anime/stream/fixture-series/staffel-1/episode-1\"",1),
        RECENT.replacen("<tr data-kind=\"sub\">","<tr>",1),
    ]{
        let o=listing(SourceRole::RECENT,&body);assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);
        assert_eq!(o.observations.len(),1);assert_eq!(o.observations[0].track,ObservationTrack::DE_DUB);
    }
}
#[test]fn recent_rows_keep_source_and_navigation_seasons(){
    let body=RECENT.replace("/anime/fixture-series/staffel-1/episode-1","/anime/fixture-series/staffel-2/episode-1");
    let o=listing(SourceRole::RECENT,&body);assert_eq!(o.observations.len(),2);
    assert!(o.observations.iter().all(|v|v.source_season==Some(1)&&v.navigation_season==Some(2)&&v.source_date_text.as_deref()==Some("30.09.2026")&&v.source_time_text.is_none()));
}
#[test]fn legacy_markup_fails_closed(){
    let legacy="<html><body><h1>Neue Episoden</h1><div class=\"newEpisodeList\"><div class=\"col-md-12\"><a href=\"/anime/stream/fixture-series/staffel-1/episode-1\"><strong>Fixture Series</strong><span class=\"blue2\">S01 E01</span><span class=\"elementFloatRight\">30.09.2026</span></a><img class=\"flag\" title=\"auf Deutsch\"></div></div></body></html>";
    let o=listing(SourceRole::RECENT,legacy);assert!(o.observations.is_empty());assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE);
    let legacy_episode="<html><head><link rel=\"canonical\" href=\"https://aniworld.to/anime/fixture-series/staffel-1/episode-1\"></head><body><div class=\"series-title\"><h1>Fixture Series</h1></div><div class=\"hosterSiteTitle\" data-season=\"1\" data-episode=\"1\"></div></body></html>";
    assert!(direct_result(legacy_episode).observations.is_empty());assert!(navigate(nav(NavigationTargetKind::EPISODE),legacy_episode).targets.is_empty());
    let legacy_series="<html><head><link rel=\"canonical\" href=\"https://aniworld.to/anime/fixture-series\"></head><body><div class=\"series-title\"><h1>Fixture Series</h1></div></body></html>";
    assert!(navigate(nav(NavigationTargetKind::OVERVIEW),legacy_series).targets.is_empty());
}
#[test]fn overview_canonical_widening_is_narrow(){
    for canonical in ["/anime/fixture-series","/anime/fixture-series/staffel-3","https://aniworld.to/anime/fixture-series/staffel-1"]{
        assert_eq!(navigate(nav(NavigationTargetKind::OVERVIEW),&SERIES.replace("/anime/fixture-series/staffel-1\"",&format!("{canonical}\""))).targets.len(),1,"{canonical}");
    }
    for canonical in ["/anime/other/staffel-1","/anime/fixture-series/staffel-1/episode-1","https://evil.test/anime/fixture-series/staffel-1"]{
        assert!(navigate(nav(NavigationTargetKind::OVERVIEW),&SERIES.replace("/anime/fixture-series/staffel-1\"",&format!("{canonical}\""))).targets.is_empty(),"{canonical}");
    }
    let mut c=nav(NavigationTargetKind::OVERVIEW);c.source_season=Some(2);
    assert!(navigate(c,SERIES).targets.is_empty());
    assert!(navigate(nav(NavigationTargetKind::OVERVIEW),&SERIES.replace("series-hero__title","series-title")).targets.is_empty());
}
#[test]fn only_the_hidden_filter_placeholder_row_is_skipped(){
    assert!(RECENT.contains("<tr class=\"new-episodes-empty\" hidden>"));
    for body in [RECENT.replace("<tr class=\"new-episodes-empty\" hidden>","<tr class=\"new-episodes-empty\">"),RECENT.replace("<tr class=\"new-episodes-empty\" hidden>","<tr hidden>"),RECENT.replace("Keine Episoden für diesen Filter.","<a href=\"/anime/fixture-series/staffel-1/episode-1\">Fixture Series</a>")]{
        let o=listing(SourceRole::RECENT,&body);assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);assert_eq!(o.observations.len(),2);
    }
}

#[test]fn the_calendar_api_gives_german_rows_as_exact_forecasts(){
    let o=listing(SourceRole::CALENDAR,CALENDAR_API);
    assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS);
    assert_eq!(o.observations.len(),3,"ja+en is skipped, ja+de and de are read, the film too");
    let sub=o.observations.iter().find(|o|o.track==ObservationTrack::DE_SUB&&o.installment.kind==ObservationInstallmentKind::EPISODE).unwrap();
    assert_eq!((sub.source_date_text.as_deref(),sub.source_time_text.as_deref(),sub.approximate),(Some("30.09.2026"),Some("18:10"),false));
    assert_eq!((sub.provider_series_key.as_deref(),sub.source_season,sub.navigation_season,sub.installment.number.as_deref()),(Some("fixture-series"),Some(1),Some(1),Some("1")));
    assert_eq!(sub.claim_kind,ObservationClaimKind::FORECAST);
    let dub=o.observations.iter().find(|o|o.track==ObservationTrack::DE_DUB).unwrap();
    assert_eq!(dub.source_time_text.as_deref(),Some("20:40"));
    let film=o.observations.iter().find(|o|o.installment.kind==ObservationInstallmentKind::FILM).unwrap();
    assert_eq!((film.source_season,film.navigation_season,film.installment.number.as_deref(),film.source_date_text.as_deref()),(None,None,Some("2"),Some("02.10.2026")));
}
#[test]fn a_calendar_api_row_that_contradicts_its_link_is_skipped_and_named(){
    let body=CALENDAR_API.replacen("\\/staffel-1\\/episode-1","\\/staffel-2\\/episode-1",1);
    let o=listing(SourceRole::CALENDAR,&body);
    assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);
    assert_eq!(o.observations.len(),2);
    assert!(o.response_reports[0].diagnostics[0].message.contains("fixture-series"));
}
#[test]fn a_calendar_api_row_whose_track_key_disagrees_with_its_languages_is_skipped(){
    let body=CALENDAR_API.replacen("\"subtitle_lang\":\"de\"","\"subtitle_lang\":\"en\"",1);
    let o=listing(SourceRole::CALENDAR,&body);
    assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::PARTIAL);
    assert!(o.observations.iter().all(|o|!(o.track==ObservationTrack::DE_SUB&&o.installment.kind==ObservationInstallmentKind::EPISODE)));
}
#[test]fn a_calendar_api_answer_that_is_not_the_schedule_fails_closed(){
    for body in ["{}","{\"2026-09-30\":{}}","{\"30.09.2026\":[]}","{\"2026-02-30\":[]}","{\"2026-09-30\":[1.5]}"]{
        let o=listing(SourceRole::CALENDAR,body);
        assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE,"{body}");assert!(o.observations.is_empty());
    }
}
#[test]fn the_postponement_thread_is_read_without_bullets_and_only_from_its_first_post(){
    let mut r=response(SourceRole::POSTPONEMENT,POSTPONEMENT_FAQ);r.final_url=Some("https://aniworld.to/faqs/15422-animeverschiebungen-3009-0045".into());
    let o:ParseOutputV1=decode(&parse(&parse_input(context(vec![SourceRole::POSTPONEMENT]),vec![r])),1024*1024).unwrap();
    assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::SUCCESS);
    let mut seen:Vec<_>=o.observations.iter().map(|o|(o.raw_title.clone(),o.source_season,o.installment.number.clone(),o.track.clone(),o.schedule_marker.clone())).collect();seen.sort_by(|a,b|a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
    assert_eq!(seen.len(),4,"{seen:?}");
    assert!(seen.contains(&("Fixture Series".into(),Some(1),Some("12".into()),ObservationTrack::DE_SUB,ObservationScheduleMarker::POSTPONED)));
    assert!(seen.contains(&("Fixture Series".into(),Some(1),Some("12".into()),ObservationTrack::DE_DUB,ObservationScheduleMarker::POSTPONED)));
    assert!(seen.contains(&("S2 Fixture Show".into(),Some(2),Some("3".into()),ObservationTrack::DE_SUB,ObservationScheduleMarker::RESCHEDULED)));
    assert!(!seen.iter().any(|s|s.2.as_deref()==Some("99")),"a reply is not the notice");
}
#[test]fn the_postponement_answer_must_come_from_the_thread_it_was_asked_for(){
    for url in ["https://aniworld.to/faqs/15423-animeverschiebungen","https://aniworld.to/faqs/15422-X","https://aniworld.to/faqs/15422/../1","https://aniworld.to/faqs/15422-"]{
        let mut r=response(SourceRole::POSTPONEMENT,POSTPONEMENT_FAQ);r.final_url=Some(url.into());
        let o:ParseOutputV1=decode(&parse(&parse_input(context(vec![SourceRole::POSTPONEMENT]),vec![r])),1024*1024).unwrap();
        assert_eq!(o.response_reports[0].outcome,ExtensionReportOutcome::FAILURE,"{url}");
    }
}
const CATALOG_PAGE:&str=include_str!("../fixtures/catalog.html");
fn nav_raw(c:NavigationContextV1,body:&str,cap:usize)->Vec<u8>{
    let expected=navigation::navigation_url(&c).unwrap_or_else(||"https://aniworld.to/invalid".into());
    let i=NavigationParseInputV1{schema_version:1,context:c,responses:vec![NavigationResponseEnvelopeV1{request_id:"navigation".into(),status:ExtensionResponseStatus::OK,http_status:Some(200),final_url:Some(expected),body_utf8:Some(body.into()),source_hash:Some("a".repeat(64))}]};
    let out=nav_parse(&encode(&i,4*1024*1024).unwrap());assert!(out.len()<=cap);out
}
fn catalog_context()->NavigationContextV1{let mut c=nav(NavigationTargetKind::CATALOG);c.provider_series_key=navigation::CATALOG_KEY.into();c}
#[test]fn catalog_plans_the_full_list_only_for_the_marker(){
    let out:NavigationPlanOutputV1=decode(&nav_plan(&encode(&catalog_context(),65536).unwrap()),65536).unwrap();
    assert_eq!(out.requests.len(),1);assert_eq!(out.requests[0].url,"https://aniworld.to/animes");
    let mut wrong=catalog_context();wrong.provider_series_key="fixture-series".into();
    let out:NavigationPlanOutputV1=decode(&nav_plan(&encode(&wrong,65536).unwrap()),65536).unwrap();assert!(out.requests.is_empty());
    let mut season=catalog_context();season.source_season=Some(1);
    let out:NavigationPlanOutputV1=decode(&nav_plan(&encode(&season,65536).unwrap()),65536).unwrap();assert!(out.requests.is_empty());
}
#[test]fn catalog_reads_key_title_and_alternative_names(){
    let out:NavigationCatalogOutputV1=decode(&nav_raw(catalog_context(),CATALOG_PAGE,navigation::CATALOG_OUTPUT_BYTES),navigation::CATALOG_OUTPUT_BYTES).unwrap();
    assert_eq!(out.entries.len(),6,"the item with an invalid key is skipped");
    let first=&out.entries[0];assert_eq!(first.provider_series_key,"demons-ascension");assert_eq!(first.title,"Demon's Ascension");
    assert_eq!(first.aliases[0],"mo tian ji","the title in front of the first name is removed");
    assert!(first.aliases.iter().all(|a|a!="demon's ascension"));
    let frieren=out.entries.iter().find(|e|e.provider_series_key=="frieren-beyond-journeys-end").unwrap();
    assert_eq!(frieren.title,"Frieren: Beyond Journey's End");
    assert!(frieren.aliases.iter().any(|a|a.contains("sousou no frieren")),"{:?}",frieren.aliases);
    assert!(out.entries.iter().all(|e|e.aliases.len()<=24));
}
#[test]fn catalog_fails_closed_without_the_list(){
    for body in [SERIES,"<html><head><link rel=\"canonical\" href=\"/animes\"></head><body></body></html>"]{
        let out:NavigationCatalogOutputV1=decode(&nav_raw(catalog_context(),body,navigation::CATALOG_OUTPUT_BYTES),navigation::CATALOG_OUTPUT_BYTES).unwrap();
        assert!(out.entries.is_empty());
    }
    let mut c=catalog_context();let expected=navigation::navigation_url(&c).unwrap();c.target_token="x".into();
    let i=NavigationParseInputV1{schema_version:1,context:c,responses:vec![NavigationResponseEnvelopeV1{request_id:"navigation".into(),status:ExtensionResponseStatus::OK,http_status:Some(200),final_url:Some("https://aniworld.to/other".into()),body_utf8:Some(CATALOG_PAGE.into()),source_hash:Some("a".repeat(64))}]};
    let _=expected;let out:NavigationCatalogOutputV1=decode(&nav_parse(&encode(&i,4*1024*1024).unwrap()),navigation::CATALOG_OUTPUT_BYTES).unwrap();
    assert!(out.entries.is_empty(),"another final URL is not the list");
}
#[test]fn season_lists_seasons_and_episodes_of_the_shown_season(){
    let c=nav(NavigationTargetKind::SEASON);
    let out:NavigationSeasonOutputV1=decode(&nav_raw(c.clone(),SERIES,65536),65536).unwrap();
    assert_eq!(out.provider_series_key,"fixture-series");assert_eq!(out.source_season,Some(1));
    assert_eq!(out.seasons,vec![1]);assert_eq!(out.episodes,vec!["1".to_string()]);
    let more=SERIES.replacen("href=\"/anime/fixture-series/staffel-1/episode-1\"","href=\"/anime/fixture-series/staffel-1/episode-1\"></a><a href=\"/anime/fixture-series/staffel-1/episode-12\"></a><a href=\"/anime/fixture-series/staffel-1/episode-2\"></a><a href=\"/anime/fixture-series/staffel-3\"></a><a href=\"/anime/fixture-series/staffel-0\"></a><a href=\"/anime/other/staffel-2\"",1);
    let out:NavigationSeasonOutputV1=decode(&nav_raw(c,&more,65536),65536).unwrap();
    assert_eq!(out.seasons,vec![1,3],"season 0 and other series are not seasons");
    assert_eq!(out.episodes,vec!["1","2","12"]);
    let out:NavigationSeasonOutputV1=decode(&nav_raw(nav(NavigationTargetKind::SEASON),RECENT,65536),65536).unwrap();
    assert!(out.seasons.is_empty()&&out.source_season.is_none(),"not a series page");
}
/// `AREX_CATALOG_PAGE=/path/to/animes.html cargo test -- --ignored live_catalog`: reads a saved live list. The guest
/// SDK reader caps arrays at 512 items, so the full answer is checked by its text here; the host reads it whole.
#[test]#[ignore]fn live_catalog(){
    extern crate std;
    let Ok(path)=std::env::var("AREX_CATALOG_PAGE")else{return;};
    let body=std::fs::read_to_string(path).unwrap();
    let entries=page::catalog(&body).unwrap();
    let raw=nav_raw(catalog_context(),&body,navigation::CATALOG_OUTPUT_BYTES);
    let text=std::string::String::from_utf8(raw.clone()).unwrap();
    std::println!("entries={} output={}B aliases={}",entries.len(),raw.len(),entries.iter().map(|e|e.aliases.len()).sum::<usize>());
    for e in entries.iter().filter(|e|e.provider_series_key.contains("attack-on-titan")||e.provider_series_key.contains("kaguya-sama")){std::println!("{} | {} | {:?}",e.provider_series_key,e.title,e.aliases);}
    assert!(entries.len()>2000);assert_eq!(text.matches("\"providerSeriesKey\"").count(),entries.len());
}
