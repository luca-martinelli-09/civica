<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** I carnet e gli abbonamenti della persona, con gli ingressi usati. */
	let { passes }: { passes: Schemas['Pass'][] } = $props();
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const today = new Date().toLocaleDateString('sv');
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.person_passes_title()}</h2></Card.Title>
	</Card.Header>
	<Card.Content>
		<ul class="flex flex-col gap-2 text-sm">
			{#each passes as p (p.id)}
				<li class={['flex flex-col', p.valid_to < today && 'opacity-60']}>
					<span class="font-medium">{p.offer_name}</span>
					<span class="text-xs text-muted-foreground">
						{date(p.valid_from)} – {date(p.valid_to)} ·
						{p.units_total === null || p.units_total === undefined
							? m.person_pass_used({ used: p.used })
							: m.person_pass_left({ left: p.remaining ?? 0, total: p.units_total })}
					</span>
				</li>
			{/each}
		</ul>
	</Card.Content>
</Card.Root>
