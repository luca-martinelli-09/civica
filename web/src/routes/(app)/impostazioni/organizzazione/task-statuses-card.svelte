<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import type { Schemas } from '#lib/api.js';
	import { m } from '#lib/paraglide/messages.js';
	import StatusesEditor from '../../progetti/[id]/statuses-editor.svelte';

	/** Gli stati con cui nasce ogni progetto nuovo e che hanno le cose da fare fuori da un progetto. */
	let { statuses }: { statuses: Schemas['Status'][] } = $props();
</script>

<PageSection title={m.tasks_statuses_title()}>
	{#snippet description()}{m.tasks_statuses_description()}{/snippet}
	<StatusesEditor path="/task-statuses" {statuses} />
</PageSection>
