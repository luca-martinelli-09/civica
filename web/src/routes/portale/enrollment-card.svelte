<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import FamilyAvatar from './family-avatar.svelte';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { enrollmentStatus } from '../(app)/offerte/status.js';
	import type { Due } from './rate.js';

	/** Un'iscrizione della famiglia in una card che apre il dettaglio: stato, rate e prossima lezione. */
	let {
		e,
		person,
		family,
		due = [],
		charged = false,
		lesson,
		many = false
	}: {
		e: Schemas['PortalEnrollment'];
		person: Schemas['PortalPerson'];
		family: { id: string }[];
		/** Le rate ancora aperte dell'iscrizione. */
		due?: Due[];
		/** Ha addebiti: senza rate aperte vuol dire pagata. */
		charged?: boolean;
		lesson?: Schemas['FamilyLesson'];
		many?: boolean;
	} = $props();
</script>

<a
	href={resolve('/portale/iscrizioni/[id]', { id: e.id })}
	class="flex h-full items-center gap-3 rounded-xl bg-card p-4 ring-1 ring-foreground/10 outline-none hover:bg-muted/40 focus-visible:ring-[3px] focus-visible:ring-ring"
>
	<span class="flex min-w-0 flex-1 flex-col gap-2">
		<span class="flex items-start gap-3">
			<span class="flex min-w-0 flex-1 flex-col">
				<span class="font-semibold">{e.offer_name}</span>
				{#if e.choices.length}
					<span class="text-sm text-muted-foreground">{e.choices.join(' · ')}</span>
				{/if}
			</span>
			{#if many}
				<span class="flex items-center gap-1.5 text-sm">
					<FamilyAvatar {person} {family} size={24} />{person.first_name}
				</span>
			{/if}
		</span>
		{#if lesson}
			<span class="text-sm first-letter:uppercase"
				>{m.portal_next_lesson({ when: dateTime(lesson.starts_at) })}</span
			>
		{/if}
		<span class="mt-auto flex flex-wrap gap-1.5">
			{#if e.status !== 'active'}
				<Chip tone="muted">{enrollmentStatus[e.status]?.() ?? e.status}</Chip>
			{/if}
			{#if due.length}
				<Chip tone={due.some((i) => i.overdue) ? 'danger' : 'warning'}>
					{m.portal_left_to_pay({ amount: money(due.reduce((s, i) => s + i.left, 0)) })}
				</Chip>
			{:else if charged}
				<Chip tone="success">{m.portal_paid()}</Chip>
			{/if}
		</span>
	</span>
	<ChevronRightIcon class="shrink-0 text-muted-foreground" aria-hidden="true" />
</a>
