import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [mail, telegram] = await Promise.all([
		api<Schemas['MailServerSettings']>('/mail-server', { fetch }),
		api<Schemas['TelegramBotSettings']>('/telegram-bot', { fetch })
	]);
	return { mail, telegram };
};
