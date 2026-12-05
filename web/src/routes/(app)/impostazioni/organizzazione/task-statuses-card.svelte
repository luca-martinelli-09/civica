<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import StatusesEditor from '../../progetti/[id]/statuses-editor.svelte';

	/** Gli stati con cui nasce ogni progetto nuovo e che hanno le cose da fare fuori da un progetto. */
	let { statuses }: { statuses: Schemas['Status'][] } = $props();
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.tasks_statuses_title()}</h2></Card.Title>
		<Card.Description>{m.tasks_statuses_description()}</Card.Description>
	</Card.Header>
	<Card.Content>
		<StatusesEditor path="/task-statuses" {statuses} />
	</Card.Content>
</Card.Root>
