<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import NoticeForm from '../notice-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.notices_new()} · {data.site.name}</title></svelte:head>

<NoticeForm from={data.from} entity={data.entity} kinds={data.kinds} />
