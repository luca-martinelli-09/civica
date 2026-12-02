<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let { cards }: { cards: Schemas['Card'][] } = $props();
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const today = new Date().toISOString().slice(0, 10);
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.person_cards_title()}</h2></Card.Title>
		{#if cards.length === 0}<Card.Description>{m.person_cards_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if cards.length > 0}
		<Card.Content>
			<ul class="flex flex-col gap-2 text-sm">
				{#each cards as c (c.id)}
					<li class={['flex flex-col', c.valid_to < today && 'opacity-60']}>
						<span class="font-medium">
							{c.card_number ? `${c.body_name} · ` : c.body_name}
							{#if c.card_number}<span class="font-mono">{c.card_number}</span>{/if}
						</span>
						<span class="text-xs text-muted-foreground">
							{c.card_type ?? ''}
							{date(c.valid_from)} – {date(c.valid_to)}
						</span>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
</Card.Root>
