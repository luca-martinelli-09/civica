<script lang="ts">
	import AnnouncementForm from '../announcement-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{data.announcement.title} · {data.site.name}</title></svelte:head>

<AnnouncementForm options={data.options} announcement={data.announcement} />
