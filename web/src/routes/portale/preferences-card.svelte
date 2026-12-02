<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le comunicazioni facoltative: si spengono qui; solleciti, ricevute e accessi arrivano sempre. */
	let items = $state<Schemas['Preference'][]>([]);
	$effect(() => {
		api<Schemas['Preference'][]>('/portal/notification-preferences')
			.then((p) => (items = p))
			.catch(() => (items = []));
	});
	const labels: Record<string, [() => string, () => string]> = {
		digest: [m.pref_digest, m.pref_digest_hint]
	};
	async function toggle(category: string, enabled: boolean) {
		await api('/portal/notification-preferences', {
			method: 'PUT',
			body: { category, enabled } satisfies Schemas['PreferenceInput']
		});
		items = items.map((i) => (i.category === category ? { ...i, enabled } : i));
	}
</script>

{#if items.length}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.pref_title()}</h2></Card.Title>
			<Card.Description>{m.pref_hint()}</Card.Description>
		</Card.Header>
		<Card.Content class="flex flex-col gap-3">
			{#each items as p (p.category)}
				<label class="flex min-h-11 items-center gap-3 text-sm">
					<Switch checked={p.enabled} onCheckedChange={(on) => toggle(p.category, on)} />
					<span>
						<span class="block font-medium">{labels[p.category]?.[0]() ?? p.category}</span>
						<span class="text-muted-foreground">{labels[p.category]?.[1]()}</span>
					</span>
				</label>
			{/each}
		</Card.Content>
	</Card.Root>
{/if}
