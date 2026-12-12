<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le lezioni delle ultime settimane e delle prossime: presenza, argomento, compiti. */
	let {
		person,
		lessons,
		recoveries
	}: {
		person: string;
		lessons: Schemas['FamilyLesson'][];
		recoveries: Schemas['OpenRecovery'][];
	} = $props();

	let notice = $state<string | null>(null);
	const reasons: Record<string, () => string> = {
		cancelled_by_staff: m.portal_recovery_cancelled,
		absence_with_notice: m.portal_recovery_absence,
		granted: m.portal_recovery_granted
	};
	const day = (d: string) => new Date(`${d}T12:00:00`).toLocaleDateString(getLocale());

	// l'avviso non si ritira dal portale: si conferma prima, nella finestra con l'errore dentro
	let asking = $state<Schemas['FamilyLesson'] | null>(null);
	async function absent() {
		notice = null;
		const r = await api<Schemas['AbsenceNoticed']>(`/portal/people/${person}/absences`, {
			method: 'POST',
			body: { occurrence_id: asking!.id } satisfies Schemas['AbsenceInput']
		});
		notice = r.recovery
			? r.expires_on
				? m.portal_absence_recovery_until({ date: day(r.expires_on) })
				: m.portal_absence_recovery()
			: m.portal_absence_noted();
	}

	type Content = { topic?: string; homework?: string; family_note?: string };
	const when = (l: Schemas['FamilyLesson']) =>
		new Date(l.starts_at).toLocaleString(getLocale(), {
			weekday: 'short',
			day: 'numeric',
			month: 'short',
			hour: '2-digit',
			minute: '2-digit'
		});
</script>

<Card.Root id="registro" class="scroll-mt-20">
	<Card.Header>
		<Card.Title><h2>{m.portal_register()}</h2></Card.Title>
		<Card.Description>{m.portal_register_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-3">
		{#if notice}<p class="text-sm" role="status">{notice}</p>{/if}
		{#if recoveries.length}
			<div class="flex flex-col gap-1 rounded-md border p-3 text-sm">
				<span class="font-medium">{m.portal_recoveries({ count: recoveries.length })}</span>
				{#each recoveries as r (r.occurrence_id)}
					<span class="text-muted-foreground">
						{[
							r.offer_name,
							reasons[r.reason]?.() ?? r.reason,
							r.expires_on ? m.portal_recovery_until({ date: day(r.expires_on) }) : ''
						]
							.filter(Boolean)
							.join(' · ')}
					</span>
				{/each}
			</div>
		{/if}
		{#if lessons.length === 0}
			<p class="text-sm text-muted-foreground">{m.portal_register_empty()}</p>
		{:else}
			<ul class="flex flex-col divide-y">
				{#each lessons as l (l.id)}
					{@const c = l.content as Content}
					<li class="flex flex-col gap-1 py-2 first:pt-0 last:pb-0">
						<span class="flex flex-wrap items-center gap-2">
							<span class="flex-1 font-medium">{l.offer_name}</span>
							{#if l.origin === 'recovery'}<Badge variant="outline">{m.recovery_badge()}</Badge
								>{/if}
							{#if l.attendance}<Badge variant="secondary">{l.attendance}</Badge>
							{:else if l.state_label}<Badge variant="outline">{l.state_label}</Badge>{/if}
						</span>
						<span class="text-sm text-muted-foreground first-letter:uppercase">{when(l)}</span>
						{#if c.topic}<span class="text-sm">{m.register_topic()}: {c.topic}</span>{/if}
						{#if c.homework}<span class="text-sm">{m.register_homework()}: {c.homework}</span>{/if}
						{#if c.family_note}<span class="text-sm">{c.family_note}</span>{/if}
						{#if l.notified}
							<Badge variant="outline" class="self-start">{m.register_notified()}</Badge>
						{:else if Date.parse(l.starts_at) > Date.now() && !l.state_label}
							<Button variant="outline" size="sm" class="self-start" onclick={() => (asking = l)}>
								{m.portal_absence()}
							</Button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>

<FormDialog
	bind:open={() => asking !== null, (o) => !o && (asking = null)}
	title={m.portal_absence_confirm()}
	description={asking ? `${asking.offer_name} · ${when(asking)}` : ''}
	submitLabel={m.portal_absence()}
	doneMessage={m.portal_absence_sent()}
	onsubmit={absent}
>
	<p class="text-sm">{m.portal_absence_confirm_hint()}</p>
</FormDialog>
