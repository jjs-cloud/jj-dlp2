import json
import re

from yt_dlp.extractor.tiktok import TikTokLiveIE as TikTokLiveIE_
from yt_dlp.utils import (
    ExtractorError,
    UserNotLive,
    format_field,
    int_or_none,
    qualities,
    str_or_none,
    url_or_none,
)
from yt_dlp.utils.traversal import traverse_obj
from yt_dlp.version import __version__ as YTDLP_VERSION

PLUGIN_VERSION = 1
DIAG_PREFIX = '[jj-tiktoklive] '
_announced = False


class TikTokLiveIE(TikTokLiveIE_, plugin_name='jj'):
    """TikTok live extractor that reads the api-live/user/room endpoint and prefers FLV over HLS."""

    def _announce(self):
        global _announced
        if not _announced:
            _announced = True
            line = json.dumps({'plugin': PLUGIN_VERSION, 'ytdlp': YTDLP_VERSION}, separators=(',', ':'))
            self._downloader.to_stderr(DIAG_PREFIX + line)

    def _call_api(self, url, room_id, query, key, status_path):
        response = traverse_obj(self._download_json(
            url, room_id, fatal=False, query=query), (key, {dict}), default={})
        # status == 2 if live, else 4.
        status = traverse_obj(response, status_path, default=None)
        return (int_or_none(status), response)

    def _extract_formats(self, live_info, path_to_stream_data, get_quality):
        formats = []
        parse_inner = lambda x: self._parse_json(x, None)

        for quality, stream in traverse_obj(live_info, (*path_to_stream_data, {parse_inner}, 'data', {dict}), default={}).items():

            sdk_params = traverse_obj(stream, ('main', 'sdk_params', {parse_inner}, {
                'vcodec': ('VCodec', {str}),
                'tbr': ('vbitrate', {int_or_none(scale=1000)}),
                'resolution': ('resolution', {lambda x: re.match(r'(?i)\d+x\d+|\d+p', x).group().lower()}),
            }))

            flv_url = traverse_obj(stream, ('main', 'flv', {url_or_none}))
            if flv_url:
                formats.append({
                    'url': flv_url,
                    'ext': 'flv',
                    'format_id': f'flv-{quality}',
                    'quality': get_quality(quality),
                    'preference': 0,  # Prefers FLV over HLS and stops core demoting HEVC-in-FLV
                    **sdk_params,
                })

            hls_url = traverse_obj(stream, ('main', 'hls', {url_or_none}))
            if hls_url:
                formats.append({
                    'url': hls_url,
                    'ext': 'mp4',
                    'protocol': 'm3u8_native',
                    'format_id': f'hls-{quality}',
                    'quality': get_quality(quality),
                    'preference': -1,
                    **sdk_params,
                })

        def get_vcodec(*keys):
            return traverse_obj(live_info, (
                'stream_url', *keys, {parse_inner}, 'VCodec', {str}))

        for stream in ('hls', 'rtmp'):
            stream_url = traverse_obj(live_info, ('stream_url', f'{stream}_pull_url', {url_or_none}))
            if stream_url:
                formats.append({
                    'url': stream_url,
                    'ext': 'mp4' if stream == 'hls' else 'flv',
                    'protocol': 'm3u8_native' if stream == 'hls' else 'https',
                    'format_id': f'{stream}-pull',
                    'vcodec': get_vcodec(f'{stream}_pull_url_params'),
                    'quality': get_quality('ORIGION'),
                    'preference': 0 if stream == 'rtmp' else -1,
                })

        for f_id, f_url in traverse_obj(live_info, ('stream_url', 'flv_pull_url', {dict}), default={}).items():
            if not url_or_none(f_url):
                continue
            formats.append({
                'url': f_url,
                'ext': 'flv',
                'format_id': f'flv-{f_id}'.lower(),
                'vcodec': get_vcodec('flv_pull_url_params', f_id),
                'quality': get_quality(f_id),
                'preference': 0,
            })

        return formats

    def _real_extract(self, url):
        self._announce()
        uploader, room_id = self._match_valid_url(url).group('uploader', 'id')
        if not room_id:
            webpage = self._download_webpage(
                format_field(uploader, None, self._UPLOADER_URL_FORMAT), uploader,
                impersonate=True, headers=self._generate_blockbuster_headers())
            room_id = traverse_obj(
                self._get_universal_data(webpage, uploader),
                ('webapp.user-detail', 'userInfo', 'user', 'roomId', {str}))

        if not room_id:
            raise UserNotLive(video_id=uploader)

        get_quality = qualities(('SD1', 'ld', 'SD2', 'sd', 'HD1', 'hd', 'FULL_HD1', 'uhd', 'ORIGION', 'origin'))

        status, live_info = self._call_api('https://www.tiktok.com/api-live/user/room', room_id, {
            'aid': '1988',
            'sourceType': '54',
            'uniqueId': uploader,
        }, 'data', ('user', 'status'))

        formats = self._extract_formats(live_info, ('liveRoom', 'streamData', 'pull_data', 'stream_data'), get_quality)
        formats += self._extract_formats(live_info, ('liveRoom', 'hevcStreamData', 'pull_data', 'stream_data'), get_quality)

        # Status 2 means live
        if status != 2:
            if not uploader:
                # If room_id is obtained via mobile share URL and cannot be refreshed, do not wait for live
                raise ExtractorError('This livestream has ended', expected=True)
            else:
                raise UserNotLive(video_id=uploader)

        uploader = uploader or traverse_obj(live_info, ('user', 'uniqueId'), ('ownerInfo', 'uniqueId'), ('owner', 'display_id'))

        return {
            'id': room_id,
            'uploader': uploader,
            'uploader_url': format_field(uploader, None, self._UPLOADER_URL_FORMAT) or None,
            'is_live': True,
            'formats': formats,
            '_format_sort_fields': ('quality', 'ext'),
            **traverse_obj(live_info, {
                'title': [('liveRoom', 'title'), 'title'],
                'uploader_id': (('user', 'ownerInfo', 'owner'), 'id', {str_or_none}),
                'creator': (('user', 'ownerInfo', 'owner'), 'nickname'),
                'concurrent_view_count': ((('liveRoom', 'liveRoomStats', 'userCount'), 'user_count', ('liveRoomStats', 'userCount')), {int_or_none}),
            }, get_all=False),
        }
