<script lang="ts">
	import UsersRoundIcon from '@lucide/svelte/icons/users-round';
	import type { Schemas } from '#lib/api.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import FamilyAvatar from './family-avatar.svelte';
	import { choose, chosen } from './famiglia.svelte.js';

	/**
	 * Il selettore della famiglia, sotto il titolo delle pagine che filtrano per persona (panoramica,
	 * le mie attività, pagamenti, documenti) o la propongono (iscrizione, prenotazione). Con una
	 * persona sola non compare.
	 */
	let { family }: { family: Schemas['PortalPerson'][] } = $props();

	const current = $derived(family.some((p) => p.id === chosen.id) ? chosen.id : '');
	const pill =
		'flex min-h-11 shrink-0 items-center gap-2 rounded-full border px-3 text-sm font-medium outline-none focus-visible:ring-[3px] focus-visible:ring-ring';
	const on = 'border-primary bg-primary text-primary-foreground';
	const off = 'bg-card hover:bg-muted';
</script>

{#if family.length > 1}
	<div role="group" aria-label={m.portal_family_switch()} class="tabs-scroll flex gap-2">
		<button
			type="button"
			class={cn(pill, current === '' ? on : off)}
			aria-pressed={current === ''}
			onclick={() => choose('')}
		>
			<UsersRoundIcon class="size-4" />
			{m.portal_family_all()}
		</button>
		{#each family as p (p.id)}
			<button
				type="button"
				class={cn(pill, 'pl-1.5', current === p.id ? on : off)}
				aria-pressed={current === p.id}
				onclick={() => choose(p.id)}
			>
				<FamilyAvatar person={p} {family} size={30} />
				{p.first_name}
			</button>
		{/each}
	</div>
{/if}
