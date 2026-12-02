<script lang="ts">
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import CircleAlertIcon from '@lucide/svelte/icons/circle-alert';
	import CircleXIcon from '@lucide/svelte/icons/circle-x';
	import type { Schemas } from '#lib/api.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** L'esito di una prenotazione all'ingresso, leggibile a colpo d'occhio. */
	let { result }: { result: Schemas['ScanResult'] } = $props();

	const titles: Record<string, () => string> = {
		ok: m.checkin_result_ok,
		already: m.checkin_result_already,
		unknown: m.checkin_result_unknown,
		not_this_list: m.checkin_result_not_this_list,
		cancelled: m.checkin_result_cancelled,
		not_today: m.checkin_result_not_today
	};
	const time = (iso: string) =>
		new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
	const Icon = $derived(
		result.result === 'ok'
			? CircleCheckIcon
			: result.result === 'already'
				? CircleAlertIcon
				: CircleXIcon
	);
</script>

<Alert.Root variant={result.result === 'ok' ? 'default' : 'destructive'} aria-live="assertive">
	<Icon />
	<Alert.Title class="text-base">{titles[result.result]?.()}</Alert.Title>
	<Alert.Description>
		{[
			result.holder,
			result.people ? m.checkin_people({ count: result.people }) : '',
			result.entered != null ? m.checkin_entered({ count: result.entered }) : '',
			result.detail,
			result.previous_at ? m.checkin_previous({ at: time(result.previous_at) }) : ''
		]
			.filter(Boolean)
			.join(' · ')}
	</Alert.Description>
</Alert.Root>
