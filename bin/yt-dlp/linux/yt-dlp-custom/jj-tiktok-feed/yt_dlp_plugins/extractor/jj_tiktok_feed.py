"""jj-dlp TikTok feed extractor.

Makes exactly ONE request to TikTok's creator item_list endpoint and prints the
newest posts of one account, with the untouched TikTok JSON of each post in the
`jj_raw` field. It never paginates and never walks the cursor back.

Usage (always with --flat-playlist so yt-dlp does not open every post):

    yt-dlp --plugin-dirs <dir containing this package> --flat-playlist --dump-json jjtiktokfeed:<secUid>

With `jjtiktokfeed:@username` it first finds the account's secUid with yt-dlp's own
TikTok user lookup (extra requests, once), then reads the feed. The secUid is in the
`channel_id` of every entry, so the caller can keep it and skip the lookup next time.
`--playlist-end N` limits the number of posts printed.

Extractor arguments (--extractor-args "jjtiktokfeed:key=value"):
    raw=0          leave the raw TikTok JSON out of each entry
    api_base=URL   use another feed endpoint (for tests)
    web_base=URL   use another site for the profile page lookup (for tests)
The device id comes from the stock option --extractor-args "tiktok:device_id=ID".

One diagnostics line per run goes to stderr as `[jj-tiktokfeed] {json}`.
Errors carry a stable `JJFEED_<CODE>:` prefix that jj-dlp classifies.
"""
import json
import re
import time

from yt_dlp.extractor.tiktok import TikTokIE, TikTokUserIE
from yt_dlp.utils import ExtractorError, traverse_obj
from yt_dlp.version import __version__ as YTDLP_VERSION

PLUGIN_VERSION = 2
DIAG_PREFIX = '[jj-tiktokfeed] '
# What this plugin needs from the stock extractor; a missing one means yt-dlp changed under us.
_SEC_UID_RE = re.compile(r'MS4wLjABAAAA[\w-]{64}')
# Same wording as yt-dlp's own error, which jj-dlp recognises.
_NO_SEC_UID = 'Unable to extract secondary user ID. Add the account with a link to one of its videos instead.'
_NEEDED = ('_build_web_query', '_parse_aweme_video_web', '_create_url', '_KNOWN_DEVICE_ID', '_DEVICE_ID', '_API_BASE_URL')


class JJTikTokFeedIE(TikTokUserIE):
    IE_NAME = 'jj:tiktokfeed'
    IE_DESC = False
    _VALID_URL = r'jjtiktokfeed:@?(?P<id>[\w.-]+)$'
    _TESTS = []

    def _diag(self, **fields):
        line = json.dumps({'plugin': PLUGIN_VERSION, 'ytdlp': YTDLP_VERSION, **fields}, ensure_ascii=False, separators=(',', ':'))
        self._downloader.to_stderr(DIAG_PREFIX + line)

    def _fail(self, code, message, **diag):
        self._diag(outcome=code.lower(), **diag)
        raise ExtractorError(f'JJFEED_{code}: {message}', expected=True)

    def _lookup_sec_uid(self, user_name):
        """The secUid of a username, found by yt-dlp's own TikTok user extractor (nothing is listed)."""
        web_base = self._configuration_arg('web_base', [None])[0]
        if web_base:
            self._UPLOADER_URL_FORMAT = web_base.rstrip('/') + '/@%s'
        stock = TikTokUserIE._real_extract(self, f'jjtiktokfeed:{user_name}')
        return traverse_obj(stock, ('id', {str}))

    def _real_extract(self, url):
        ident = self._match_id(url)
        missing = [name for name in _NEEDED if not hasattr(self, name)]
        if missing:
            self._fail('INCOMPATIBLE', f'yt-dlp {YTDLP_VERSION} lacks {", ".join(missing)}', sec_uid=ident)
        looked_up = not _SEC_UID_RE.fullmatch(ident)
        sec_uid = self._lookup_sec_uid(ident) if looked_up else ident
        if not sec_uid:
            raise ExtractorError(_NO_SEC_UID, expected=True)
        if not self._downloader.params.get('extract_flat'):
            self.report_warning('jjtiktokfeed needs --flat-playlist; without it yt-dlp opens every post')

        api_base = (self._configuration_arg('api_base', [None])[0] or self._API_BASE_URL)
        keep_raw = self._configuration_arg('raw', ['1'])[0] != '0'
        started = time.monotonic()
        base = {'sec_uid': sec_uid, 'looked_up': looked_up, 'device_id': self._DEVICE_ID, 'device_known': bool(self._KNOWN_DEVICE_ID)}

        # One request. The cursor is "now", so the page holds the newest posts.
        content, handle = self._download_webpage_handle(
            api_base, sec_uid, 'Downloading feed', fatal=False, expected_status=lambda _: True,
            query=self._build_web_query(sec_uid, int(time.time() * 1000)))
        ms = round((time.monotonic() - started) * 1000)
        status = getattr(handle, 'status', None)
        size = len(content) if content else 0
        base.update(http=status, bytes=size, ms=ms)

        if content is None or handle is None:
            self._fail('NO_RESPONSE', 'the request failed before any response arrived', **base)
        if status is not None and status >= 400:
            self._fail(f'HTTP_{status}', f'TikTok answered HTTP {status}', head=content[:200], **base)
        if not content.strip():
            self._fail('EMPTY_BODY', 'TikTok answered with an empty body', **base)
        try:
            response = json.loads(content)
        except ValueError:
            self._fail('BAD_JSON', 'the response is not JSON', head=content[:200], **base)
        if not isinstance(response, dict):
            self._fail('BAD_JSON', 'the response is not a JSON object', head=content[:200], **base)

        code = response.get('statusCode', response.get('status_code'))
        items = response.get('itemList')
        base.update(api_status=code, api_keys=sorted(response)[:20], has_more=response.get('hasMorePrevious', response.get('hasMore')))
        if items is None and code not in (None, 0):
            self._fail(f'API_{code}', f'TikTok API status {code}: {response.get("statusMsg") or response.get("status_msg") or ""}'.strip(), **base)
        items = [v for v in (items or []) if isinstance(v, dict) and v.get('id')]
        limit = self._downloader.params.get('playlistend')
        if isinstance(limit, int) and limit > 0:
            items = items[:limit]

        entries = []
        for video in items:
            video_id = str(video['id'])
            owner = traverse_obj(video, ('author', 'uniqueId'), ('author', {str}), ('authorInfo', 'uniqueId'), get_all=False)
            page_url = self._create_url(owner, video_id)
            info = self._parse_aweme_video_web(video, page_url, video_id, extract_flat=True)
            info.update({
                'webpage_url': page_url,
                'jj_pinned': bool(video.get('isPinnedItem') or video.get('is_top')),
                'jj_photo': bool(video.get('imagePost')),
                'jj_secuid_match': traverse_obj(video, ('author', 'secUid'), ('authorInfo', 'secUid'), get_all=False) in (None, sec_uid),
            })
            if keep_raw:
                info['jj_raw'] = video
            entries.append(self.url_result(page_url, TikTokIE, **info))

        self._diag(outcome='ok' if entries else 'empty', items=len(entries), ids=[e['id'] for e in entries], **base)
        return self.playlist_result(entries, sec_uid, sec_uid)
