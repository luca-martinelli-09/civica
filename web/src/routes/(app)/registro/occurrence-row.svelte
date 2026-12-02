<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Una lezione nell'elenco: ora, offerta e allievo, aula e insegnante, stato. */
	let { o }: { o: Schemas['OccurrenceRow'] } = $props();
	const time = (s: string) =>
		new Date(s).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
</script>

<a
	href={resolve('/(app)/registro/[id]', { id: o.id })}
	class="flex min-h-14 items-center gap-3 px-3 py-2 hover:bg-muted/50"
	class:opacity-60={!o.active}
>
	<span class="w-12 shrink-0 text-sm font-medium tabular-nums">{time(o.starts_at)}</span>
	<span class="flex min-w-0 flex-1 flex-col">
		<span class="truncate font-medium">
			{[o.offer_name, o.pupil_name].filter(Boolean).join(' · ')}
		</span>
		<span class="truncate text-xs text-muted-foreground">
			{[`${time(o.starts_at)}–${time(o.ends_at)}`, o.space_name, o.staff_name]
				.filter(Boolean)
				.join(' · ')}
		</span>
	</span>
	{#if o.origin === 'recovery'}<Badge variant="outline">{m.recovery_badge()}</Badge>{/if}
	{#if o.origin === 'extra'}<Badge variant="outline">{m.extra_badge()}</Badge>{/if}
	<Badge variant={o.state ? 'secondary' : 'outline'}>
		{o.state_label ?? m.register_to_record()}
	</Badge>
</a>
