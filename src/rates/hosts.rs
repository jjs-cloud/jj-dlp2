//! Hosts grouped by how gallery-dl counts posts, generated from the gallery-dl 1.32.21 extractor sources.

/// Sites whose extractors report a whole listing as one post, so `--post-range` cannot limit them; use `--range`.
pub const POST_RANGE_IGNORED: &[&str] = &[
    "2ch.org", "8chan.moe", "a.mg-renders.net", "adultphotosets.best", "arca.live", "archiveofourown.org",
    "behance.net", "bilibili.com", "booth.pm", "catbox.moe", "ci-en.net", "clonr.co", "comicartfans.com",
    "coomerfans.com", "cosplayrule34.com", "cyberdrop.cr", "cyberfile.me", "downloads.khinsider.com",
    "dynasty-scans.com", "erome.com", "everia.club", "exhentai.org", "fapachi.com", "fapello.com", "febri.jp",
    "fitnakedgirls.com", "foriio.com", "girlsreleased.com", "girlswithmuscle.com", "gofile.io", "imagebam.com",
    "imagefap.com", "imagepond.net", "imgbox.com", "imgpile.com", "imgpv.com", "lensdump.com", "mangoxo.com",
    "members.luscious.net", "mixdrop.ag", "myfigurecollection.net", "news.sankakucomplex.com", "nudostar.tv",
    "pictoa.com", "pixeldrain.com", "pixhost.cc", "pornhub.com", "postimg.cc", "seiga.nicovideo.jp", "silverpic.net",
    "snapchat.com", "tapas.io", "thefap.net", "tistory.com", "uploadir.com", "urlgalleries.com", "vanilla-rock.com",
    "vanlifetrader.com", "vk.com", "vsco.co", "warosu.org", "webmshare.com", "webtoons.com", "wikiart.org",
    "xasiat.com", "xfolio.jp",
];

/// Sites where only some URL types report one post at a time, so `--post-range` may or may not limit a run.
pub const POST_RANGE_PARTIAL: &[&str] = &[
    "artfight.net", "artstation.com", "facebook.com", "filester.me", "flickr.com", "hentai-foundry.com", "imgur.com",
    "mangadex.org", "motherless.xxx", "sex.com", "steamcommunity.com", "tiktok.com", "topfaps.com",
    "wallpapercave.com", "weasyl.com", "x.com",
];
