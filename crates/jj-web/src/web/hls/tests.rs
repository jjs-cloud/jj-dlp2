use super::*;
use serde_json::json;

const MP4: &str = "mov,mp4,m4a,3gp,3g2,mj2";
const WEBM: &str = "matroska,webm";

fn probe_of(container: &str, video: Option<(&str, &str)>, audio: Option<&str>, duration: Option<f64>) -> Probe {
    Probe { container: container.into(), video: video.map(|(c, p)| VideoInfo { codec: c.into(), pix_fmt: p.into() }), audio: audio.map(String::from), duration }
}

fn plan_args(plan: &Plan, span: Span) -> Vec<String> {
    ffmpeg_args(Path::new("/r/a.ts"), Path::new("/t/s1"), 1, plan, span).iter().map(|a| a.to_string_lossy().into_owned()).collect()
}

fn has_pair(args: &[String], a: &str, b: &str) -> bool {
    args.windows(2).any(|w| w[0] == a && w[1] == b)
}

#[test]
fn parses_streams_and_duration() {
    let v = json!({
        "streams": [
            { "codec_type": "video", "codec_name": "hevc", "pix_fmt": "yuv420p10le" },
            { "codec_type": "audio", "codec_name": "aac" }
        ],
        "format": { "duration": "12.5", "format_name": "mpegts" }
    });
    let p = parse_probe(&v);
    assert_eq!(p.video, Some(VideoInfo { codec: "hevc".into(), pix_fmt: "yuv420p10le".into() }));
    assert_eq!(p.audio.as_deref(), Some("aac"));
    assert_eq!(p.duration, Some(12.5));
    assert!(p.is_mpegts());
    assert!(!parse_probe(&json!({ "format": { "format_name": MP4 } })).is_mpegts());
    assert_eq!(parse_probe(&json!({})), Probe { container: String::new(), video: None, audio: None, duration: None });
    let cover = json!({ "streams": [{ "codec_type": "video", "codec_name": "mjpeg", "pix_fmt": "yuvj420p", "disposition": { "attached_pic": 1 } }] });
    assert_eq!(parse_probe(&cover).video, None);
}

#[test]
fn pixel_formats_give_bit_depth_and_chroma() {
    assert_eq!(pix_parts("yuv420p"), (Some(8), Some("4:2:0")));
    assert_eq!(pix_parts("yuvj420p"), (Some(8), Some("4:2:0")));
    assert_eq!(pix_parts("yuv420p10le"), (Some(10), Some("4:2:0")));
    assert_eq!(pix_parts("yuv444p12be"), (Some(12), Some("4:4:4")));
    assert_eq!(pix_parts("yuv422p"), (Some(8), Some("4:2:2")));
    assert_eq!(pix_parts("nv12"), (Some(8), Some("4:2:0")));
    assert_eq!(pix_parts("gbrp"), (None, None));
    assert_eq!(pix_parts(""), (None, None));
}

#[test]
fn media_types_name_everything_that_decides_playback() {
    let p = probe_of(MP4, Some(("hevc", "yuv420p10le")), Some("aac"), None);
    let kind = media_type(&p, Path::new("/r/a.mp4"), false);
    assert_eq!(kind.key, "hevc|10bit|420|aac|mp4");
    assert_eq!(kind.label, "HEVC \u{b7} 10-bit \u{b7} 4:2:0 \u{b7} AAC \u{b7} MP4");
    let live = media_type(&probe_of("mpegts", Some(("h264", "yuv420p")), Some("aac"), None), Path::new("/r/a.mp4"), true);
    assert_eq!(live.key, "h264|8bit|420|aac|mpeg-ts|live");
    assert!(live.label.ends_with("MPEG-TS \u{b7} Live"));
    let webm = media_type(&probe_of(WEBM, Some(("av1", "yuv420p")), None, None), Path::new("/r/a.webm"), false);
    assert_eq!(webm.key, "av1|8bit|420|noaudio|webm");
    assert!(webm.label.contains("No audio") && webm.label.contains("WebM"));
}

#[test]
fn defaults_play_hevc_directly_and_stream_the_rest() {
    let direct = |p: &Probe| default_method(p, false);
    assert_eq!(direct(&probe_of(MP4, Some(("h264", "yuv420p")), Some("aac"), None)), Method::Direct);
    assert_eq!(direct(&probe_of(MP4, Some(("hevc", "yuv420p")), Some("aac"), None)), Method::Direct);
    assert_eq!(direct(&probe_of(MP4, Some(("hevc", "yuv420p10le")), Some("aac"), None)), Method::Direct);
    assert_eq!(direct(&probe_of(WEBM, Some(("vp9", "yuv420p")), Some("opus"), None)), Method::Direct);
    assert_eq!(direct(&probe_of(MP4, None, Some("aac"), None)), Method::Direct);
    assert_eq!(direct(&probe_of("mpegts", Some(("h264", "yuv420p")), Some("aac"), None)), Method::Copy);
    assert_eq!(direct(&probe_of(WEBM, Some(("h264", "yuv420p")), Some("aac"), None)), Method::Copy);
    assert_eq!(direct(&probe_of(MP4, Some(("h264", "yuv420p")), Some("ac3"), None)), Method::Copy);
    assert_eq!(direct(&probe_of(WEBM, Some(("av1", "yuv420p")), Some("opus"), None)), Method::Encode);
    assert_eq!(direct(&probe_of(MP4, Some(("h264", "yuv420p10le")), Some("aac"), None)), Method::Encode);
    assert_eq!(direct(&probe_of(MP4, Some(("hevc", "yuv444p")), Some("aac"), None)), Method::Encode);
    let live = |p: &Probe| default_method(p, true);
    assert_eq!(live(&probe_of(MP4, Some(("hevc", "yuv420p")), Some("aac"), None)), Method::Copy);
    assert_eq!(live(&probe_of(WEBM, Some(("vp9", "yuv420p")), Some("opus"), None)), Method::Copy);
    assert_eq!(live(&probe_of(WEBM, Some(("av1", "yuv420p")), Some("opus"), None)), Method::Encode);
}

#[test]
fn copy_keeps_the_video_and_encode_never_does() {
    let hevc = probe_of("mpegts", Some(("hevc", "yuv420p10le")), Some("aac"), Some(60.0));
    let copy = make_plan(&hevc, false, Method::Copy).unwrap();
    assert!(copy.copy_video && copy.copy_audio && copy.fmp4 && copy.hvc1 && copy.aac_copy);
    let encode = make_plan(&hevc, false, Method::Encode).unwrap();
    assert!(!encode.copy_video && encode.copy_audio && !encode.fmp4 && !encode.hvc1);
    let h264 = make_plan(&probe_of("mpegts", Some(("h264", "yuv420p")), Some("aac"), None), false, Method::Copy).unwrap();
    assert!(h264.copy_video && !h264.fmp4 && !h264.hvc1);
    let opus = make_plan(&probe_of(WEBM, Some(("vp9", "yuv420p")), Some("opus"), None), true, Method::Copy).unwrap();
    assert!(opus.copy_video && opus.copy_audio && opus.fmp4 && !opus.aac_copy);
    let ac3 = make_plan(&probe_of(MP4, Some(("h264", "yuv420p")), Some("ac3"), None), false, Method::Copy).unwrap();
    assert!(ac3.copy_video && !ac3.copy_audio);
    let odd = make_plan(&probe_of(MP4, Some(("mpeg4", "yuv420p")), Some("aac"), None), false, Method::Copy).unwrap();
    assert!(!odd.copy_video);
    assert_eq!(make_plan(&probe_of(MP4, None, None, None), false, Method::Copy), None);
}

#[test]
fn only_a_finished_encode_gets_a_full_playlist_up_front() {
    let hevc = probe_of(MP4, Some(("hevc", "yuv420p")), Some("aac"), Some(3600.0));
    assert!(make_plan(&hevc, false, Method::Encode).unwrap().synthetic());
    assert!(!make_plan(&hevc, true, Method::Encode).unwrap().synthetic());
    assert!(!make_plan(&hevc, false, Method::Copy).unwrap().synthetic());
    let unknown = probe_of(MP4, Some(("hevc", "yuv420p")), Some("aac"), None);
    assert!(!make_plan(&unknown, false, Method::Encode).unwrap().synthetic());
}

#[test]
fn synthetic_playlist_lists_every_segment() {
    let text = String::from_utf8(synthetic_playlist(7, 5.0)).unwrap();
    assert!(text.contains("#EXT-X-PLAYLIST-TYPE:VOD"));
    assert!(text.contains("seg7_00000.ts") && text.contains("seg7_00002.ts"));
    assert!(!text.contains("seg7_00003.ts"));
    assert!(text.contains("#EXTINF:1.000,\nseg7_00002.ts"));
    assert!(text.ends_with("#EXT-X-ENDLIST\n"));
    assert!(String::from_utf8(synthetic_playlist(1, 0.0)).unwrap().contains("seg1_00000.ts"));
}

#[test]
fn args_follow_growing_files_and_pick_codecs() {
    let copy = make_plan(&probe_of("mpegts", Some(("h264", "yuv420p")), Some("aac"), None), true, Method::Copy).unwrap();
    let a = plan_args(&copy, WHOLE);
    assert!(has_pair(&a, "-follow", "1"));
    assert!(has_pair(&a, "-c:v", "copy"));
    assert!(has_pair(&a, "-c:a", "copy"));
    assert!(!a.iter().any(|x| x == "-bsf:a" || x == "-tag:v"));
    assert!(a.iter().any(|x| x.ends_with("seg1_%05d.ts")));
    let enc = make_plan(&probe_of(MP4, Some(("av1", "yuv420p")), Some("opus"), Some(90.0)), false, Method::Encode).unwrap();
    let a = plan_args(&enc, WHOLE);
    assert!(!a.iter().any(|x| x == "-follow" || x == "-ss"));
    assert!(has_pair(&a, "-preset", "ultrafast"));
    assert!(has_pair(&a, "-c:a", "aac"));
}

#[test]
fn copied_hevc_is_tagged_and_its_aac_is_fixed_for_mp4() {
    let hevc = make_plan(&probe_of("mpegts", Some(("hevc", "yuv420p")), Some("aac"), None), false, Method::Copy).unwrap();
    let a = plan_args(&hevc, WHOLE);
    assert!(has_pair(&a, "-tag:v", "hvc1"));
    assert!(has_pair(&a, "-bsf:a", "aac_adtstoasc"));
    assert!(has_pair(&a, "-hls_segment_type", "fmp4"));
    assert!(a.iter().any(|x| x.ends_with("seg1_%05d.m4s")));
}

#[test]
fn a_restart_seeks_and_numbers_its_segments() {
    let plan = make_plan(&probe_of(MP4, Some(("av1", "yuv420p")), Some("aac"), Some(300.0)), false, Method::Encode).unwrap();
    let a = plan_args(&plan, Span { start: 20, limit: Some(25) });
    assert!(has_pair(&a, "-ss", "40"));
    assert!(has_pair(&a, "-t", "10"));
    assert!(has_pair(&a, "-start_number", "20"));
    assert!(has_pair(&a, "-output_ts_offset", "40"));
    let first = plan_args(&plan, WHOLE);
    assert!(!first.iter().any(|x| x == "-ss" || x == "-t" || x == "-start_number"));
}

#[test]
fn growing_playlists_start_at_zero() {
    let live = b"#EXTM3U\n#EXT-X-VERSION:6\n#EXTINF:2.0,\nseg1_00000.ts\n";
    assert!(String::from_utf8(with_start_at_zero(live)).unwrap().starts_with("#EXTM3U\n#EXT-X-START:TIME-OFFSET=0\n"));
    let done = b"#EXTM3U\n#EXTINF:2.0,\nseg1_00000.ts\n#EXT-X-ENDLIST\n";
    assert_eq!(with_start_at_zero(done), done.to_vec());
}

#[test]
fn segment_names_are_checked() {
    assert_eq!(parse_segment("seg12_00034.ts"), Some((12, Some(34))));
    assert_eq!(parse_segment("seg12_00034.m4s"), Some((12, Some(34))));
    assert_eq!(parse_segment("seg12_init.mp4"), Some((12, None)));
    assert_eq!(parse_segment("seg12_init.mp4.tmp"), None);
    assert_eq!(parse_segment("seg12_00034.ts.tmp"), None);
    assert_eq!(parse_segment("../seg1_00001.ts"), None);
    assert_eq!(parse_segment("seg_00001.ts"), None);
    assert_eq!(parse_segment("index.m3u8"), None);
}
