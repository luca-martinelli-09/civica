<script lang="ts">
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { statuses } from './status.js';

	let { status }: { status: string } = $props();
	const s = $derived(statuses[status]);
</script>

<Badge variant={s?.variant ?? 'outline'}>{s?.label() ?? status}</Badge>
