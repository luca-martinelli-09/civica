<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Le attività aperte alle iscrizioni, con il link per iscriversi dal portale (fuori dall'iframe). */
	let { offers }: { offers: Schemas['PortalOffer'][] } = $props();
</script>

{#if offers.length === 0}
	<p class="text-sm text-muted-foreground">{m.portal_no_offers()}</p>
{/if}
{#each offers as o (o.id)}
	<article class="flex items-center justify-between gap-3 rounded-lg border bg-card p-3">
		<div class="min-w-0">
			<h2 class="truncate font-medium">{o.name}</h2>
			<p class="text-sm text-muted-foreground">
				{o.starts_on ? date(o.starts_on) : ''}
				{o.base_cents ? `· ${m.public_offers_from({ amount: money(o.base_cents) })}` : ''}
			</p>
		</div>
		<!-- eslint-disable svelte/no-navigation-without-resolve -- da resolve(), più l'ancora -->
		<a
			href={`${resolve('/portale/iscrizioni')}#iscriviti`}
			target="_blank"
			rel="noopener"
			class="shrink-0 rounded-md bg-primary px-3 py-2 text-sm font-medium text-primary-foreground outline-none focus-visible:ring-[3px] focus-visible:ring-ring"
		>
			{m.public_offers_enroll()}
		</a>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
	</article>
{/each}
