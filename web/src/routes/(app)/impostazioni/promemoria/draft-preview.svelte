<script lang="ts">
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { date, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { reminderTemplates, type DunningPolicy } from '#lib/reminders.js';

	/** Chi riceverebbe cosa con le regole che si stanno scrivendo, prima di salvarle. */
	let {
		draft
	}: {
		draft: () => Omit<Schemas['ReminderPreviewInput'], 'days' | 'policy'> & {
			policy?: DunningPolicy;
		};
	} = $props();

	const AHEAD = 30;
	const SHOWN = 8;
	let pending = $state(false);
	let error = $state<string | null>(null);
	let found = $state<Schemas['UpcomingReminder'][] | null>(null);
	const now = $derived(found?.filter((r) => r.on === today() && r.recipients.length).length ?? 0);

	async function show() {
		pending = true;
		error = null;
		try {
			found = await api<Schemas['UpcomingReminder'][]>('/reminders/preview', {
				method: 'POST',
				body: { ...draft(), days: AHEAD }
			});
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}
</script>

<div class="flex flex-col gap-3">
	<Button variant="outline" class="self-start" onclick={show} disabled={pending}>
		{#if pending}<Spinner data-icon="inline-start" />{/if}
		{m.rem_try()}
	</Button>
	{#if error}<ErrorAlert message={error} />{/if}
	<div aria-live="polite" class="text-sm">
		{#if found}
			<p class={now ? 'font-medium' : 'text-muted-foreground'}>
				{m.rem_try_result({ today: now, total: found.length, days: AHEAD })}
			</p>
			<ul class="mt-2 flex flex-col gap-1 text-muted-foreground">
				{#each found.slice(0, SHOWN) as r, i (i)}
					<li>
						{date(r.on)} · {r.person_name} · {r.subject} ·
						{reminderTemplates[r.template]?.() ?? r.template}
					</li>
				{/each}
			</ul>
			{#if found.length > SHOWN}
				<p class="mt-1 text-muted-foreground">{m.rem_try_more({ count: found.length - SHOWN })}</p>
			{/if}
		{/if}
	</div>
</div>
