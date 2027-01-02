-- The showcase's channel signed in to YouTube, Instagram and X, for what the review of an upload says.
-- Written by write.py.

INSERT INTO network_connection (account_id, profile_id, status, identity_id, identity_name, scopes, expires_at, connected_at)
SELECT a.id, c.profile_id, 'connected', 'state-' || a.network, 'Space Archives',
    CASE a.network WHEN 'youtube' THEN 'https://www.googleapis.com/auth/youtube' WHEN 'x' THEN 'tweet.read tweet.write users.read media.write offline.access'
        ELSE 'instagram_basic instagram_content_publish instagram_manage_insights pages_show_list pages_read_engagement' END,
    4102444800000, 1767225600000
FROM network_account a JOIN channel c ON c.id = a.channel_id WHERE c.name = 'Space Archives' AND a.network IN ('youtube', 'instagram_reels', 'x');
