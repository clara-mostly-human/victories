python3 one.py a-cpu10 --threads 10; sleep 4
python3 one.py a-gpu24 --threads 24 --gpu 1 --gpu-min 1024; sleep 4
python3 one.py a-f16bg-c6 --threads 6 --gpu 1 --gpu-min 1024 --feeders 16 --feeder-qos 9; sleep 4
python3 one.py a-f16ut-c4 --threads 4 --gpu 1 --gpu-min 1024 --feeders 16 --feeder-qos 17; sleep 4
python3 one.py a-f24ut-c4 --threads 4 --gpu 1 --gpu-min 256 --feeders 24 --feeder-qos 17
