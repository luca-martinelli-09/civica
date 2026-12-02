<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Il codice di condotta da accettare, per sé o per i minori di cui si è tutori. */
	let items = $state<Schemas['PortalConduct'][]>([]);
	const load = async () => {
		items = await api<Schemas['PortalConduct'][]>('/portal/conduct');
	};
	$effect(() => {
		load().catch(() => (items = []));
	});
	async function accept(c: Schemas['PortalConduct']) {
		await api('/portal/conduct/accept', {
			method: 'POST',
			body: {
				conduct_code_id: c.code.id,
				person_id: c.person_id
			} satisfies Schemas['PortalAcceptInput']
		});
		await load();
	}
</script>

{#each items as c (`${c.code.id}-${c.person_id}`)}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{c.code.title}</h2></Card.Title>
			<Card.Description>{m.safeguarding_accept_for({ name: c.person_name })}</Card.Description>
		</Card.Header>
		<Card.Content>
			<div class="max-h-64 overflow-y-auto rounded-md border p-3 text-sm whitespace-pre-line">
				{c.code.body}
			</div>
		</Card.Content>
		<Card.Footer>
			<Button onclick={() => accept(c)}>{m.safeguarding_accept()}</Button>
		</Card.Footer>
	</Card.Root>
{/each}
